//! The knowledge map: real science the amnesiac survivor recovers.
//!
//! The science is fixed data (`assets/knowledge/*.toml`, embedded in the
//! binary); the seed only decides each survivor's path through it.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// What doing something teaches: an action and its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    /// Digging a material (`Material::name`).
    Dig,
    /// Crafting an item (`Item::id`).
    Craft,
}

/// One action that adds experience to a node.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnBy {
    pub action: ActionKind,
    pub what: String,
    pub xp: u32,
}

/// What knowing a node makes possible.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unlocks {
    /// Recipe outputs, as `Item::id` strings.
    #[serde(default)]
    pub recipes: Vec<String>,
    /// HUD module ids.
    #[serde(default)]
    pub hud: Vec<String>,
    /// Ship repair ids.
    #[serde(default)]
    pub repairs: Vec<String>,
}

/// One piece of real science.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub domain: String,
    pub title: String,
    /// One or two true sentences.
    pub summary: String,
    /// All of these must be known first.
    #[serde(default)]
    pub requires: Vec<String>,
    /// At least one of these must be known first, if non-empty.
    #[serde(default)]
    pub requires_any: Vec<String>,
    #[serde(default)]
    pub unlocks: Unlocks,
    #[serde(default)]
    pub learn_by: Vec<LearnBy>,
    /// Experience needed by doing; 0 = only artefacts teach it.
    #[serde(default)]
    pub xp: u32,
    /// Memory fragment this node unlocks, if any.
    #[serde(default)]
    pub memory: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    node: Vec<Node>,
}

/// Why knowledge data was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GraphError {
    #[error("bad knowledge file: {0}")]
    Toml(String),
    #[error("node `{0}` is defined twice")]
    Duplicate(String),
    #[error("node `{node}` refers to unknown `{missing}`")]
    Unknown { node: String, missing: String },
    #[error("prerequisites form a cycle through `{0}`")]
    Cycle(String),
}

/// The validated knowledge map.
#[derive(Debug, Clone)]
pub struct Graph {
    nodes: Vec<Node>,
    index: HashMap<String, usize>,
}

const FILES: [&str; 8] = [
    include_str!("../../../assets/knowledge/survival.toml"),
    include_str!("../../../assets/knowledge/materials.toml"),
    include_str!("../../../assets/knowledge/metallurgy.toml"),
    include_str!("../../../assets/knowledge/chemistry.toml"),
    include_str!("../../../assets/knowledge/biology.toml"),
    include_str!("../../../assets/knowledge/electronics.toml"),
    include_str!("../../../assets/knowledge/energy.toml"),
    include_str!("../../../assets/knowledge/optics.toml"),
];

impl Graph {
    /// Parses and validates knowledge files.
    ///
    /// # Errors
    /// Bad TOML, a duplicate id, a reference to an unknown node, or a cycle.
    pub fn parse(files: &[&str]) -> Result<Graph, GraphError> {
        let mut nodes = Vec::new();
        for text in files {
            let file: File = toml::from_str(text).map_err(|e| GraphError::Toml(e.to_string()))?;
            nodes.extend(file.node);
        }
        let mut index = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            if index.insert(n.id.clone(), i).is_some() {
                return Err(GraphError::Duplicate(n.id.clone()));
            }
        }
        for n in &nodes {
            if let Some(missing) = prerequisites(n).find(|r| !index.contains_key(*r)) {
                return Err(GraphError::Unknown {
                    node: n.id.clone(),
                    missing: missing.to_owned(),
                });
            }
        }
        let graph = Graph { nodes, index };
        // Depth-first search with colours: 1 = on the stack, 2 = done.
        let mut colour = vec![0u8; graph.nodes.len()];
        for start in 0..graph.nodes.len() {
            graph.visit(start, &mut colour)?;
        }
        Ok(graph)
    }

    fn visit(&self, i: usize, colour: &mut [u8]) -> Result<(), GraphError> {
        match colour[i] {
            1 => return Err(GraphError::Cycle(self.nodes[i].id.clone())),
            2 => return Ok(()),
            _ => {}
        }
        colour[i] = 1;
        for r in prerequisites(&self.nodes[i]) {
            self.visit(self.index[r], colour)?;
        }
        colour[i] = 2;
        Ok(())
    }

    /// The map shipped with the game.
    ///
    /// # Panics
    /// If the embedded data is invalid (the tests rule that out).
    #[must_use]
    pub fn embedded() -> &'static Graph {
        static GRAPH: OnceLock<Graph> = OnceLock::new();
        GRAPH.get_or_init(|| Graph::parse(&FILES).expect("embedded knowledge is valid"))
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Node> {
        self.index.get(id).map(|&i| &self.nodes[i])
    }

    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// 0 for a node with no prerequisites, else one more than its deepest one.
    #[must_use]
    pub fn tier(&self, id: &str) -> u32 {
        self.get(id).map_or(0, |n| {
            prerequisites(n)
                .map(|r| self.tier(r) + 1)
                .max()
                .unwrap_or(0)
        })
    }
}

/// Every node a node depends on, `requires` then `requires_any`.
fn prerequisites(n: &Node) -> impl Iterator<Item = &str> {
    n.requires.iter().chain(&n.requires_any).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::recipes;
    use crate::matter::material;
    use crate::voxel::Voxel;

    fn node(id: &str, requires: &[&str]) -> String {
        let req: Vec<String> = requires.iter().map(|r| format!("\"{r}\"")).collect();
        format!(
            "[[node]]\nid = \"{id}\"\ndomain = \"survival\"\ntitle = \"{id}\"\nsummary = \"s\"\nrequires = [{}]\nxp = 3\n",
            req.join(", ")
        )
    }

    #[test]
    fn parse_rejects_duplicates_unknown_refs_and_cycles() {
        let dup = node("a", &[]) + &node("a", &[]);
        assert_eq!(
            Graph::parse(&[&dup]).unwrap_err(),
            GraphError::Duplicate("a".into())
        );
        let unknown = node("a", &["zz"]);
        assert_eq!(
            Graph::parse(&[&unknown]).unwrap_err(),
            GraphError::Unknown {
                node: "a".into(),
                missing: "zz".into()
            }
        );
        let cycle = node("a", &["b"]) + &node("b", &["a"]);
        assert!(matches!(
            Graph::parse(&[&cycle]).unwrap_err(),
            GraphError::Cycle(_)
        ));
        assert!(matches!(
            Graph::parse(&["not toml ["]).unwrap_err(),
            GraphError::Toml(_)
        ));
    }

    #[test]
    fn tier_counts_the_longest_prerequisite_chain() {
        let data = node("a", &[]) + &node("b", &["a"]) + &node("c", &["a", "b"]);
        let g = Graph::parse(&[&data]).unwrap();
        assert_eq!([g.tier("a"), g.tier("b"), g.tier("c")], [0, 1, 2]);
    }

    #[test]
    fn embedded_graph_is_valid() {
        assert_eq!(Graph::embedded().nodes().len(), 20);
    }

    fn recipe_ids() -> Vec<String> {
        recipes().iter().map(|r| r.output.id()).collect()
    }

    #[test]
    fn every_recipe_is_unlocked() {
        let g = Graph::embedded();
        for id in recipe_ids() {
            assert!(
                g.nodes().iter().any(|n| n.unlocks.recipes.contains(&id)),
                "no node unlocks {id}"
            );
        }
    }

    #[test]
    fn every_unlock_is_a_real_recipe() {
        let ids = recipe_ids();
        for n in Graph::embedded().nodes() {
            for r in &n.unlocks.recipes {
                assert!(ids.contains(r), "{} unlocks unknown recipe {r}", n.id);
            }
        }
    }

    #[test]
    fn learn_by_names_real_things() {
        let materials: Vec<&str> = (0..=255u8)
            .filter_map(|v| material(Voxel(v)).map(|m| m.name))
            .collect();
        let ids = recipe_ids();
        for n in Graph::embedded().nodes() {
            for l in &n.learn_by {
                match l.action {
                    ActionKind::Dig => assert!(
                        materials.contains(&l.what.as_str()),
                        "{}: no material {}",
                        n.id,
                        l.what
                    ),
                    ActionKind::Craft => {
                        assert!(ids.contains(&l.what), "{}: no recipe {}", n.id, l.what);
                    }
                }
            }
        }
    }

    #[test]
    fn every_node_is_learnable_by_doing() {
        for n in Graph::embedded().nodes() {
            assert!((3..=10).contains(&n.xp), "{} xp {}", n.id, n.xp);
            assert!(!n.learn_by.is_empty(), "{} has no learn_by", n.id);
        }
    }

    #[test]
    fn summaries_are_short() {
        for n in Graph::embedded().nodes() {
            assert!(!n.summary.is_empty(), "{}", n.id);
            assert!(n.summary.chars().count() <= 280, "{} is too long", n.id);
        }
    }
}
