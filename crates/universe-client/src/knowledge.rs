//! The survivor's recovered knowledge and the state of their helmet.

use bevy::prelude::*;
use universe_core::Seed;
use universe_procgen::artefact::{self, Kind};
use universe_procgen::craft::{Gear, Station};
use universe_procgen::hud::{Modules, can_read};
use universe_procgen::knowledge::{ActionKind, Graph, Mind, rows};
use universe_procgen::memory::{Memories, Story};
use universe_render::WorldGen;

use crate::dialogue::News;
use crate::interact::{Digging, Target};
use crate::keymap::{Action, Keymap};

/// What this survivor knows; legacy (everything) unless a fresh world says otherwise.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Memory(pub Mind);

/// Doing something; every node it completes is announced. `story` is the
/// crash world's seed, which names the ship and crew in memories.
pub fn learn(memory: &mut Memory, news: &mut News, story: Seed, kind: ActionKind, what: &str) {
    let learnt = memory.0.act(Graph::embedded(), kind, what);
    announce(news, story, &learnt, None);
}

/// Studying an artefact that teaches `id`.
pub fn studied(memory: &mut Memory, news: &mut News, story: Seed, id: &str) {
    let graph = Graph::embedded();
    let learnt = memory.0.study(graph, id);
    let lead = graph.get(id).map(|n| {
        if learnt.is_empty() && !memory.0.knows(id) {
            format!("Studied: {} (I need to understand more first)", n.title)
        } else {
            format!("Studied: {}. {}", n.title, n.summary)
        }
    });
    announce(news, story, &learnt, lead);
}

/// One HUD line: what was studied, what came back, and any memory it woke.
fn announce(news: &mut News, seed: Seed, learnt: &[String], lead: Option<String>) {
    let graph = Graph::embedded();
    let mut parts: Vec<String> = lead.into_iter().collect();
    let titles: Vec<&str> = learnt
        .iter()
        .filter_map(|id| graph.get(id))
        .map(|n| n.title.as_str())
        .collect();
    if !titles.is_empty() {
        parts.push(format!("Remembered: {}.", titles.join(", ")));
    }
    let story = Story::new(seed);
    for id in learnt {
        let fragment = graph.get(id).and_then(|n| {
            Memories::embedded()
                .fragments()
                .iter()
                .find(|f| !n.memory.is_empty() && f.id == n.memory)
        });
        if let Some(f) = fragment {
            parts.push(story.fill(&f.text));
        }
    }
    if !parts.is_empty() {
        news.post(&[parts.join(" ")]);
    }
}

/// The survivor's first thought on waking: the memories left, then what the
/// world around looks like.
#[must_use]
pub fn first_thoughts(
    graph: &Graph,
    mind: &Mind,
    scenario: Option<universe_procgen::scenario::Scenario>,
) -> String {
    let opening = opening_line(graph, mind);
    match scenario {
        Some(s) => format!("{opening} {}", s.impression()),
        None => opening,
    }
}

/// The line when the last repair makes the wreck a ship again.
#[must_use]
pub fn ship_restored(name: &str) -> String {
    format!(
        "The {name} is whole again. Her electrolyser needs ice or snow: lay snow blocks beside her to make hydrogen, then board with B."
    )
}

/// Devices are taken apart at a workbench, not smashed in the street.
#[must_use]
pub fn may_dismantle(stations: &[Station]) -> bool {
    stations.contains(&Station::Workbench)
}

/// Suit energy (EN, of 100) spent powering a terminal to read it.
const TERMINAL_ENERGY: f32 = 5.0;

/// Reading the artefact under the crosshair while the talk key is held.
#[derive(Resource, Debug, Default)]
pub struct Study {
    cell: Option<[i32; 3]>,
    progress: f32,
    /// Finished; wait for the key to be let go before reading again.
    done: bool,
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
pub fn study(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    target: Res<Target>,
    world: Res<WorldGen>,
    mut state: ResMut<Study>,
    (mut memory, mut news, session): (ResMut<Memory>, ResMut<News>, Res<crate::session::Session>),
    (mut digging, equipment, mut vitals): (
        ResMut<Digging>,
        Res<Equipment>,
        ResMut<crate::vitals::Vitals>,
    ),
) {
    let key = map.key(Action::Talk);
    let artefact = target
        .0
        .map(|hit| (hit.cell, world.voxel(hit.cell[0], hit.cell[1], hit.cell[2])))
        .and_then(|(cell, v)| artefact::kind(v).map(|k| (cell, k)));
    let Some((cell, kind)) = artefact.filter(|_| keys.pressed(key)) else {
        *state = Study::default();
        return;
    };
    if state.cell != Some(cell) {
        *state = Study {
            cell: Some(cell),
            ..Study::default()
        };
    }
    if state.done {
        return;
    }
    match kind {
        Kind::Device => {
            digging.say("a device: put a workbench beside it, then dig it to take it apart".into());
            state.done = true;
            return;
        }
        Kind::Drive | Kind::Terminal if !can_read(kind, equipment.modules()) => {
            digging.say(format!(
                "a {}: reading it needs a wrist computer",
                kind.name()
            ));
            state.done = true;
            return;
        }
        Kind::Book | Kind::Drive | Kind::Terminal => {}
    }
    state.progress += time.delta_secs() / artefact::study_seconds(kind);
    if state.progress < 1.0 {
        digging.say(format!(
            "reading the {}... {:.0}%",
            kind.name(),
            state.progress * 100.0
        ));
        return;
    }
    state.done = true;
    if kind == Kind::Terminal {
        // Waking a dead terminal takes power from the suit.
        vitals.energy = (vitals.energy - TERMINAL_ENERGY).max(0.0);
    }
    let id = artefact::teaches(Graph::embedded(), world.world.seed, cell);
    studied(&mut memory, &mut news, session.origin(), id);
}

/// The first thing an amnesiac survivor thinks, naming their seeded memories.
#[must_use]
pub fn opening_line(graph: &Graph, mind: &Mind) -> String {
    let titles: Vec<String> = rows(graph, mind)
        .into_iter()
        .filter(|r| r.domain != "survival" && mind.knows(&r.id))
        .map(|r| sentence_case(&r.title))
        .collect();
    let list = match titles.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => "little more".to_owned(),
    };
    format!(
        "My helmet is cracked. I remember fire, shelter, clean water... and {list}. Nothing else."
    )
}

/// A title as it reads mid-sentence: "Reading rocks" -> "reading rocks".
fn sentence_case(title: &str) -> String {
    let mut chars = title.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

pub use universe_procgen::hud::Helmet;

/// What the survivor wears; decides which HUD modules work.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Equipment {
    pub helmet: Helmet,
    pub wrist: bool,
}

impl Equipment {
    #[must_use]
    pub fn modules(self) -> Modules {
        universe_procgen::hud::modules(self.helmet, self.wrist)
    }

    /// Puts on crafted gear if it improves on what is worn.
    pub fn equip(&mut self, gear: Gear) -> bool {
        match Helmet::of(gear) {
            Some(h) if h.rank() > self.helmet.rank() => {
                self.helmet = h;
                true
            }
            Some(_) => false,
            None if self.wrist => false,
            None => {
                self.wrist = true;
                true
            }
        }
    }
}

/// A brand-new world whose survivor has not woken yet; holds the world seed.
#[derive(Resource, Debug, Clone, Copy)]
pub struct CrashStart(pub u64);

/// `--sandbox`: hand out the test kit once the world (and any save) is in.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Sandbox;

#[derive(Debug, Default)]
pub struct KnowledgePlugin {
    /// `--sandbox` was given.
    pub sandbox: bool,
}

impl Plugin for KnowledgePlugin {
    fn build(&self, app: &mut App) {
        // The wreck is the other half of the survivor's start.
        app.add_plugins((crate::wreck::WreckPlugin, crate::moves::MovesPlugin));
        if self.sandbox {
            app.insert_resource(Sandbox);
        }
        app.init_resource::<Memory>()
            .init_resource::<Equipment>()
            .init_resource::<Study>()
            .add_systems(
                Update,
                sandbox
                    .run_if(resource_exists::<Sandbox>)
                    .run_if(not(resource_exists::<crate::session::Pending>))
                    .in_set(universe_render::InWorld),
            );
    }
}

fn sandbox(
    mut commands: Commands,
    player: Option<Single<&crate::player::Player>>,
    mut inventory: ResMut<crate::inventory::Inventory>,
    mut memory: ResMut<Memory>,
    mut equipment: ResMut<Equipment>,
    mut news: ResMut<News>,
) {
    if player.is_none() {
        return; // Spawned next frame.
    }
    inventory.sandbox_kit();
    memory.0 = Mind::legacy();
    *equipment = Equipment::default();
    news.post(&["Sandbox: every weapon, tool and recipe. Fire with the left button.".into()]);
    commands.remove_resource::<Sandbox>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_thought_names_memories_and_the_world() {
        let g = Graph::embedded();
        let mind = Mind::starting(g, Seed(4));
        let s = universe_procgen::scenario::Scenario::Natives;
        let line = first_thoughts(g, &mind, Some(s));
        assert!(line.starts_with(&opening_line(g, &mind)), "{line}");
        assert!(line.ends_with(s.impression()), "{line}");
        assert_eq!(first_thoughts(g, &mind, None), opening_line(g, &mind));
    }

    #[test]
    fn a_repaired_ship_says_how_to_fuel_her() {
        let line = ship_restored("Kestrel");
        assert!(line.contains("Kestrel") && line.contains("snow"), "{line}");
        // Snow blocks are a survival recipe every survivor starts with.
        let g = Graph::embedded();
        for s in 0..16 {
            assert!(
                Mind::starting(g, Seed(s)).can_craft(g, "block:11"),
                "seed {s}"
            );
        }
    }

    #[test]
    fn equipping_never_downgrades() {
        use universe_procgen::craft::Gear;
        let mut e = Equipment {
            helmet: Helmet::Cracked,
            wrist: false,
        };
        assert!(e.equip(Gear::HelmetMk2));
        assert!(!e.equip(Gear::HelmetMk1), "Mk1 is worse than Mk2");
        assert_eq!(e.helmet, Helmet::Mk2);
        let mut legacy = Equipment::default();
        assert!(!legacy.equip(Gear::HelmetMk2), "an intact helmet is best");
    }

    #[test]
    fn the_first_wrist_computer_is_worn() {
        use universe_procgen::craft::Gear;
        let mut e = Equipment {
            helmet: Helmet::Cracked,
            wrist: false,
        };
        assert!(!e.modules().memories);
        assert!(e.equip(Gear::WristComputer));
        assert!(!e.equip(Gear::WristComputer), "one is enough");
        assert!(e.modules().memories && e.modules().drives);
    }

    #[test]
    fn devices_need_a_workbench() {
        use universe_procgen::craft::Station;
        assert!(!may_dismantle(&[Station::Hand]));
        assert!(may_dismantle(&[Station::Hand, Station::Workbench]));
    }

    #[test]
    fn opening_line_names_the_seeded_memories() {
        let graph = Graph::embedded();
        let mind = Mind {
            legacy: false,
            known: [
                "fire",
                "shelter",
                "water_filtering",
                "woodworking",
                "ore_recognition",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            notes: std::collections::BTreeMap::new(),
        };
        let line = opening_line(graph, &mind);
        let wood = sentence_case(&graph.get("woodworking").unwrap().title);
        let rocks = sentence_case(&graph.get("ore_recognition").unwrap().title);
        assert_eq!(rocks, "reading rocks");
        assert!(
            line.starts_with("My helmet is cracked. I remember fire, shelter, clean water... and ")
        );
        assert!(line.ends_with(". Nothing else."), "{line}");
        assert!(
            line.contains(&format!("{wood} and {rocks}"))
                || line.contains(&format!("{rocks} and {wood}")),
            "{line}"
        );
        let three = Mind {
            known: mind
                .known
                .iter()
                .cloned()
                .chain(["cultivation".into()])
                .collect(),
            ..mind
        };
        assert_eq!(
            opening_line(graph, &three).matches(", ").count(),
            3,
            "two commas from the basics, one in the list"
        );
    }
}
