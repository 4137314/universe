//! Memories of the accident, returning as the survivor relearns the world.
//!
//! Fragments are fixed text tied to knowledge nodes; their slots (the ship,
//! the captain, what went wrong, the crew) are filled from the world seed.

use std::sync::OnceLock;

use serde::Deserialize;
use universe_core::Seed;

use crate::knowledge::{Graph, Mind};

/// One recollection, unlocked by knowing `node`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fragment {
    pub id: String,
    pub node: String,
    /// First person; slots `{ship}`, `{captain}`, `{cause}`, `{crew}`.
    pub text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    fragment: Vec<Fragment>,
}

/// The seeded facts the fragments speak of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Story {
    pub ship: String,
    pub captain: String,
    pub cause: String,
    pub crew: u32,
}

const SHIPS: [&str; 8] = [
    "Kestrel", "Halcyon", "Meridian", "Tern", "Anselm", "Corvid", "Lodestar", "Vesper",
];
const CAPTAINS: [&str; 8] = [
    "Captain Varga",
    "Captain Masr",
    "Captain Rhee",
    "Captain Oyelaran",
    "Captain Ferro",
    "Captain Lund",
    "Captain Hollis",
    "Captain Sefa",
];
/// Real failure modes of crewed spacecraft.
const CAUSES: [&str; 6] = [
    "a micrometeoroid holed the coolant loop",
    "a coolant pump seized and the reactor scrammed",
    "the star tracker failed and we drifted off the transfer orbit",
    "a solar storm burnt out the avionics bus",
    "a propellant line froze during the deorbit burn",
    "a docking collision buckled the aft hull",
];

impl Story {
    #[must_use]
    pub fn new(seed: Seed) -> Story {
        let mut rng = seed.derive("story").rng();
        let mut pick = |n: usize| (rng.next_u64() % n as u64) as usize;
        Story {
            ship: SHIPS[pick(SHIPS.len())].to_owned(),
            captain: CAPTAINS[pick(CAPTAINS.len())].to_owned(),
            cause: CAUSES[pick(CAUSES.len())].to_owned(),
            crew: 3 + pick(5) as u32,
        }
    }

    /// A fragment's text with its slots filled.
    #[must_use]
    pub fn fill(&self, text: &str) -> String {
        text.replace("{ship}", &self.ship)
            .replace("{captain}", &self.captain)
            .replace("{cause}", &self.cause)
            .replace("{crew}", &self.crew.to_string())
    }
}

/// Every fragment shipped with the game.
#[derive(Debug, Clone)]
pub struct Memories {
    fragments: Vec<Fragment>,
}

impl Memories {
    /// # Panics
    /// If the embedded data is invalid (the tests rule that out).
    #[must_use]
    pub fn embedded() -> &'static Memories {
        static MEMORIES: OnceLock<Memories> = OnceLock::new();
        MEMORIES.get_or_init(|| {
            let file: File =
                toml::from_str(include_str!("../../../assets/knowledge/memories.toml"))
                    .expect("embedded memories are valid");
            Memories {
                fragments: file.fragment,
            }
        })
    }

    #[must_use]
    pub fn fragments(&self) -> &[Fragment] {
        &self.fragments
    }

    /// What the survivor remembers: fragments of known nodes, earliest
    /// knowledge first, slots filled from the world seed.
    #[must_use]
    pub fn recalled(&self, graph: &Graph, mind: &Mind, seed: Seed) -> Vec<String> {
        let story = Story::new(seed);
        let mut known: Vec<(u32, usize, &Fragment)> = self
            .fragments
            .iter()
            .enumerate()
            .filter(|(_, f)| mind.knows(&f.node))
            .map(|(i, f)| (graph.tier(&f.node), i, f))
            .collect();
        known.sort_by_key(|&(tier, i, _)| (tier, i));
        known
            .into_iter()
            .map(|(_, _, f)| story.fill(&f.text))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knowing(ids: &[&str]) -> Mind {
        Mind {
            legacy: false,
            known: ids.iter().map(|&s| s.to_owned()).collect(),
            notes: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn memories_follow_knowledge() {
        let (g, m) = (Graph::embedded(), Memories::embedded());
        let basics = knowing(&["fire", "shelter", "water_filtering"]);
        let first = m.recalled(g, &basics, Seed(3));
        assert_eq!(first.len(), 1);
        assert!(!first[0].contains('{'), "{}", first[0]);
        let more = knowing(&["fire", "shelter", "water_filtering", "woodworking"]);
        assert_eq!(m.recalled(g, &more, Seed(3)).len(), 2);
    }

    #[test]
    fn legacy_remembers_everything() {
        let (g, m) = (Graph::embedded(), Memories::embedded());
        let all = m.recalled(g, &Mind::legacy(), Seed(1));
        assert_eq!(all.len(), 10);
        assert!(all.iter().all(|t| !t.contains('{')));
    }

    #[test]
    fn story_is_seeded() {
        let ships: std::collections::BTreeSet<String> =
            (0..16).map(|s| Story::new(Seed(s)).ship).collect();
        assert!(ships.len() >= 2);
        assert_eq!(Story::new(Seed(4)), Story::new(Seed(4)));
    }

    #[test]
    fn every_memory_names_a_real_fragment() {
        let (g, m) = (Graph::embedded(), Memories::embedded());
        for f in m.fragments() {
            let node = g.get(&f.node).expect("fragment node exists");
            assert_eq!(node.memory, f.id, "{} must point back", f.node);
        }
        for n in g.nodes().iter().filter(|n| !n.memory.is_empty()) {
            assert!(m.fragments().iter().any(|f| f.id == n.memory), "{}", n.id);
        }
    }
}
