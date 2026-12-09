//! Talking with aliens: listen, trade, take and hand in work.
//!
//! `E` on an alien opens the dialogue; `1` listens (learning their words),
//! `2` sells the suit's cargo at their prices, `3` asks for work or hands it
//! in, `5` buys a shuttle from friends, `4`/`Esc` leaves. Hostile factions refuse to talk.

use std::fmt::Write as _;

use bevy::prelude::*;
use universe_procgen::matter::Resource as Element;
use universe_procgen::society::{Deed, Job, Rank, Society, Temperament};
use universe_render::{InWorld, WorldGen};

use crate::inventory::Inventory;

/// The world's politics.
#[derive(Resource, Debug, Clone)]
pub struct Politics(pub Society);

/// Jobs the player accepted.
#[derive(Resource, Debug, Default)]
pub struct Jobs(pub Vec<Job>);

/// Latest story line, shown on the HUD for a while.
#[derive(Resource, Debug, Default)]
pub struct News {
    pub text: String,
    pub left: f32,
}

impl News {
    pub fn post(&mut self, lines: &[String]) {
        if let Some(last) = lines.last() {
            last.clone_into(&mut self.text);
            self.left = 8.0;
        }
    }
}

/// An open conversation.
#[derive(Resource, Debug)]
pub struct Dialogue {
    pub faction: usize,
    /// Seed of the species' language (for the lexicon).
    pub language: u64,
    /// What they just said, as the player reads it.
    pub line: String,
    /// A job on the table, not yet accepted.
    pub offer: Option<Job>,
    pub message: String,
    pub roll: u64,
}

#[derive(Component)]
struct Panel;

#[derive(Debug, Default)]
pub struct DialoguePlugin;

impl Plugin for DialoguePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Jobs>()
            .init_resource::<News>()
            .add_systems(
                Update,
                (
                    politics,
                    (keys, draw)
                        .chain()
                        .distributive_run_if(resource_exists::<Dialogue>),
                )
                    .in_set(InWorld),
            );
    }
}

/// Politics move on in real time.
fn politics(
    time: Res<Time>,
    politics: Option<ResMut<Politics>>,
    mut news: ResMut<News>,
    session: Res<crate::session::Session>,
) {
    news.left = (news.left - time.delta_secs()).max(0.0);
    // Nobody here: no politics, but thoughts still fade.
    if !session.people() {
        return;
    }
    if let Some(mut p) = politics {
        let lines = p.0.tick(f64::from(time.delta_secs()));
        news.post(&lines);
    }
}

/// Sells everything the faction will buy; returns credits earned.
fn sell_all(
    society: &Society,
    faction: usize,
    kind: universe_procgen::biome::PlanetKind,
    inventory: &mut Inventory,
) -> f32 {
    let mut total = 0.0;
    for r in Element::ALL {
        let kg = inventory.cargo.kg(r);
        let price = society.price(faction, kind, r);
        if kg > 0.0 && price > 0.0 {
            total += kg * price;
            inventory.cargo.resources.remove(&r);
        }
    }
    total
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldGen>,
    mut dialogue: ResMut<Dialogue>,
    mut politics: ResMut<Politics>,
    mut jobs: ResMut<Jobs>,
    mut inventory: ResMut<Inventory>,
    mut lexicon: ResMut<crate::creatures::Lexicon>,
    mut news: ResMut<News>,
    (session, mut owned): (
        Res<crate::session::Session>,
        ResMut<crate::ships::Possessions>,
    ),
    panel: Query<Entity, With<Panel>>,
) {
    let f = dialogue.faction;
    let kind = world.world.planet.kind;
    let society = &mut politics.0;
    let refuses = society.rank(f) <= Rank::Hostile;
    let mut lines = Vec::new();
    if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Digit4) {
        commands.remove_resource::<Dialogue>();
        for e in &panel {
            commands.entity(e).despawn();
        }
        return;
    }
    if refuses {
        return;
    }
    if keys.just_pressed(KeyCode::Digit1) {
        let before = lexicon.0.progress(dialogue.language);
        dialogue.roll = universe_core::splitmix64(dialogue.roll);
        let sentence = universe_procgen::language::Language::utterance(dialogue.roll);
        let lang =
            universe_procgen::language::Language::generate(universe_core::Seed(dialogue.language));
        dialogue.line = lexicon.0.hear(dialogue.language, &lang, sentence);
        if lexicon.0.progress(dialogue.language) > before {
            lines.extend(society.deed(Deed::Learned { faction: f }));
            dialogue.message = "you understand a little more of them".into();
        }
    } else if keys.just_pressed(KeyCode::Digit2) {
        let credits = sell_all(society, f, kind, &mut inventory);
        if credits > 0.0 {
            society.credits += credits;
            lines.extend(society.deed(Deed::Trade {
                faction: f,
                credits,
            }));
            dialogue.message = format!("sold your cargo for {credits:.2} cr");
        } else {
            dialogue.message = "nothing they want to buy".into();
        }
    } else if keys.just_pressed(KeyCode::Digit5) {
        dialogue.message =
            match crate::ships::can_buy_in(session.generation, society.rank(f), society.credits) {
                Ok(()) => {
                    society.credits -= crate::ships::SHUTTLE_PRICE;
                    let name = format!(
                        "{} shuttle {}",
                        society.factions[f].name,
                        owned.ships.len() + 1
                    );
                    owned.ships.push(crate::ships::OwnedShip {
                        name,
                        world: session.name.clone(),
                        pos: None,
                        hydrogen: 0.0,
                    });
                    format!(
                        "bought a shuttle for {:.0} cr: parked beside you, B to board",
                        crate::ships::SHUTTLE_PRICE
                    )
                }
                Err(e) => e.into(),
            };
    } else if keys.just_pressed(KeyCode::Digit3) {
        work(
            &mut dialogue,
            society,
            kind,
            &mut jobs,
            &mut inventory,
            &mut lines,
        );
    }
    news.post(&lines);
}

/// Hands in a finished delivery, accepts an offer, or asks for one.
fn work(
    dialogue: &mut Dialogue,
    society: &mut Society,
    kind: universe_procgen::biome::PlanetKind,
    jobs: &mut Jobs,
    inventory: &mut Inventory,
    lines: &mut Vec<String>,
) {
    let f = dialogue.faction;
    if let Some(i) = jobs.0.iter().position(|j| j.faction() == f) {
        match jobs.0[i] {
            Job::Deliver {
                resource,
                kg,
                reward,
                ..
            } => {
                let have = inventory.cargo.kg(resource);
                if have + 1e-4 >= kg {
                    let left = have - kg;
                    if left > 1e-4 {
                        inventory.cargo.resources.insert(resource, left);
                    } else {
                        inventory.cargo.resources.remove(&resource);
                    }
                    society.credits += reward;
                    jobs.0.remove(i);
                    lines.extend(society.deed(Deed::Contract { faction: f }));
                    dialogue.message = format!("delivered; paid {reward:.0} cr");
                } else {
                    dialogue.message =
                        format!("you still owe {:.1} kg {}", kg - have, resource.name());
                }
            }
            Job::Eliminate { target, .. } => {
                dialogue.message = format!("the {} still live", society.factions[target].name);
            }
        }
        return;
    }
    if let Some(job) = dialogue.offer.take() {
        jobs.0.push(job);
        dialogue.message = "job accepted".into();
    } else {
        dialogue.roll = universe_core::splitmix64(dialogue.roll);
        dialogue.offer = society.offer_job(f, kind, dialogue.roll);
        dialogue.message = if dialogue.offer.is_some() {
            "press 3 again to accept".into()
        } else {
            "no work for you".into()
        };
    }
}

fn describe(job: &Job, society: &Society) -> String {
    match *job {
        Job::Deliver {
            resource,
            kg,
            reward,
            ..
        } => {
            format!(
                "bring {kg:.1} kg of {} ({}) for {reward:.0} cr",
                resource.name(),
                resource.symbol()
            )
        }
        Job::Eliminate { target, reward, .. } => {
            format!(
                "kill one of the {} for {reward:.0} cr",
                society.factions[target].name
            )
        }
    }
}

fn draw(
    mut commands: Commands,
    dialogue: Res<Dialogue>,
    politics: Res<Politics>,
    jobs: Res<Jobs>,
    world: Res<WorldGen>,
    inventory: Res<Inventory>,
    mut panel: Query<&mut Text, With<Panel>>,
) {
    let Ok(mut text) = panel.single_mut() else {
        commands.spawn((
            Panel,
            Text::default(),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.9, 0.95, 1.0)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(25.0),
                bottom: Val::Px(90.0),
                width: Val::Percent(50.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.1, 0.9)),
            GlobalZIndex(40),
        ));
        return;
    };
    let s = &politics.0;
    let f = dialogue.faction;
    let faction = &s.factions[f];
    let temper = match faction.temperament {
        Temperament::Mercantile => "traders",
        Temperament::Scholarly => "scholars",
        Temperament::Militant => "warriors",
    };
    let mut out = format!(
        "{}  -  {temper}{}\nthey see you as {} ({:+.0})",
        faction.name,
        if faction.coalition {
            ", coalition member"
        } else {
            ""
        },
        s.rank(f).name(),
        s.standing[f]
    );
    if s.bounty[f] > 0.0 {
        let _ = write!(out, "   BOUNTY {:.0} cr", s.bounty[f]);
    }
    let _ = write!(out, "\n\n\"{}\"\n\n", dialogue.line);
    if s.rank(f) <= Rank::Hostile {
        out.push_str("They turn away and will not deal with you.\n\n4 leave");
    } else {
        let kind = world.world.planet.kind;
        let value: f32 = Element::ALL
            .iter()
            .map(|&r| s.price(f, kind, r) * inventory.cargo.kg(r))
            .sum();
        let _ = writeln!(out, "they would pay {value:.2} cr for your cargo");
        let job = jobs
            .0
            .iter()
            .find(|j| j.faction() == f)
            .or(dialogue.offer.as_ref());
        if let Some(j) = job {
            let _ = writeln!(out, "job: {}", describe(j, s));
        }
        out.push_str("1 listen   2 sell cargo   3 work   4 leave   5 buy a shuttle");
    }
    if !dialogue.message.is_empty() {
        let _ = write!(out, "\n> {}", dialogue.message);
    }
    if text.0 != out {
        text.0 = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    #[test]
    fn news_fades_on_alone_worlds_too() {
        let mut world = World::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs(1));
        world.insert_resource(time);
        world.insert_resource(News {
            text: "x".into(),
            left: 8.0,
        });
        world.insert_resource(crate::session::Session {
            name: "t".into(),
            seed: 1,
            dir: None,
            online: false,
            home: 1,
            generation: 2,
            scenario: Some(universe_procgen::scenario::Scenario::Alone),
        });
        world.run_system_once(politics).unwrap();
        assert!(world.resource::<News>().left < 8.0);
    }
}
