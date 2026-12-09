//! The survivor's recovered knowledge and the state of their helmet.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use universe_core::Seed;
use universe_procgen::artefact::{self, Kind};
use universe_procgen::craft::Station;
use universe_procgen::knowledge::{ActionKind, Graph, Mind, rows};
use universe_procgen::memory::{Memories, Story};
use universe_render::WorldGen;

use crate::dialogue::News;
use crate::interact::{Digging, Target};
use crate::keymap::{Action, Keymap};

/// What this survivor knows; legacy (everything) unless a fresh world says otherwise.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Memory(pub Mind);

/// Doing something; every node it completes is announced.
pub fn learn(memory: &mut Memory, news: &mut News, seed: Seed, kind: ActionKind, what: &str) {
    let learnt = memory.0.act(Graph::embedded(), kind, what);
    announce(news, seed, &learnt, None);
}

/// Studying an artefact that teaches `id`.
pub fn studied(memory: &mut Memory, news: &mut News, seed: Seed, id: &str) {
    let graph = Graph::embedded();
    let learnt = memory.0.study(graph, id);
    let lead = graph.get(id).map(|n| {
        if learnt.is_empty() && !memory.0.knows(id) {
            format!("Studied: {} (I need to understand more first)", n.title)
        } else {
            format!("Studied: {}. {}", n.title, n.summary)
        }
    });
    announce(news, seed, &learnt, lead);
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

/// Devices are taken apart at a workbench, not smashed in the street.
#[must_use]
pub fn may_dismantle(stations: &[Station]) -> bool {
    stations.contains(&Station::Workbench)
}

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
    (mut memory, mut news): (ResMut<Memory>, ResMut<News>),
    mut digging: ResMut<Digging>,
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
        Kind::Drive | Kind::Terminal => {
            digging.say(format!(
                "a {}: reading it needs a wrist computer",
                kind.name()
            ));
            state.done = true;
            return;
        }
        Kind::Book => {}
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
    let seed = world.world.seed;
    let id = artefact::teaches(Graph::embedded(), seed, cell);
    studied(&mut memory, &mut news, seed, id);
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

/// The helmet's HUD hardware.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Helmet {
    /// Worlds from before the crash: the full HUD.
    #[default]
    Intact,
    /// After the crash: no compass, no status line.
    Cracked,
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
        if self.sandbox {
            app.insert_resource(Sandbox);
        }
        app.init_resource::<Memory>()
            .init_resource::<Helmet>()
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
    mut helmet: ResMut<Helmet>,
    mut news: ResMut<News>,
) {
    if player.is_none() {
        return; // Spawned next frame.
    }
    inventory.sandbox_kit();
    memory.0 = Mind::legacy();
    *helmet = Helmet::Intact;
    news.post(&["Sandbox: every weapon, tool and recipe. Fire with the left button.".into()]);
    commands.remove_resource::<Sandbox>();
}

#[cfg(test)]
mod tests {
    use super::*;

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
