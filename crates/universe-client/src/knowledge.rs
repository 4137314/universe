//! The survivor's recovered knowledge and the state of their helmet.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use universe_procgen::knowledge::{ActionKind, Graph, Mind, rows};

use crate::dialogue::News;

/// What this survivor knows; legacy (everything) unless a fresh world says otherwise.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Memory(pub Mind);

/// Doing something; every node it completes is announced.
pub fn learn(memory: &mut Memory, news: &mut News, kind: ActionKind, what: &str) {
    let graph = Graph::embedded();
    let titles: Vec<&str> = memory
        .0
        .act(graph, kind, what)
        .iter()
        .filter_map(|id| graph.get(id))
        .map(|n| n.title.as_str())
        .collect();
    if !titles.is_empty() {
        news.post(&[format!("Remembered: {}", titles.join(", "))]);
    }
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
