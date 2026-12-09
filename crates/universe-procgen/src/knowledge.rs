//! The knowledge map: real science the amnesiac survivor recovers.
//!
//! The science is fixed data (`assets/knowledge/*.toml`, embedded in the
//! binary); the seed only decides each survivor's path through it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use universe_core::Seed;

/// What doing something teaches: an action and its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    /// Digging a material (`Material::name`).
    Dig,
    /// Crafting an item (`Item::id`).
    Craft,
    /// Doing a move (`MoveId::id`) or an athletic event (`land_3m`, ...).
    Move,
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
    /// Known from the start by every survivor, old saves included.
    #[serde(default)]
    pub innate: bool,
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

const FILES: [&str; 10] = [
    include_str!("../../../assets/knowledge/survival.toml"),
    include_str!("../../../assets/knowledge/materials.toml"),
    include_str!("../../../assets/knowledge/metallurgy.toml"),
    include_str!("../../../assets/knowledge/chemistry.toml"),
    include_str!("../../../assets/knowledge/biology.toml"),
    include_str!("../../../assets/knowledge/electronics.toml"),
    include_str!("../../../assets/knowledge/energy.toml"),
    include_str!("../../../assets/knowledge/optics.toml"),
    include_str!("../../../assets/knowledge/computing.toml"),
    include_str!("../../../assets/knowledge/athletics.toml"),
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

/// What one survivor knows: learnt nodes and partial progress ("notes").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mind {
    /// A world from before amnesia: everything is known, even nodes added later.
    #[serde(default)]
    pub legacy: bool,
    #[serde(default)]
    pub known: BTreeSet<String>,
    /// Experience towards nodes not yet known.
    #[serde(default)]
    pub notes: BTreeMap<String, u32>,
}

impl Default for Mind {
    fn default() -> Self {
        Mind::legacy()
    }
}

impl Mind {
    /// Knows everything.
    #[must_use]
    pub fn legacy() -> Mind {
        Mind {
            legacy: true,
            known: BTreeSet::new(),
            notes: BTreeMap::new(),
        }
    }

    /// An amnesiac survivor: survival basics plus two or three seeded memories.
    #[must_use]
    pub fn starting(graph: &Graph, seed: Seed) -> Mind {
        let survival = |id: &str| graph.get(id).is_some_and(|n| n.domain == "survival");
        let mut known: BTreeSet<String> = graph
            .nodes()
            .iter()
            .filter(|n| survival(&n.id) || n.innate)
            .map(|n| n.id.clone())
            .collect();
        // Athletics are learned by doing, never remembered: seeds keep their memories.
        let mut pool: Vec<&str> = graph
            .nodes()
            .iter()
            .filter(|n| {
                n.domain != "athletics" && !survival(&n.id) && prerequisites(n).all(survival)
            })
            .map(|n| n.id.as_str())
            .collect();
        let mut rng = seed.derive("memories").rng();
        let draws = 2 + (rng.next_u64() % 2) as usize;
        for _ in 0..draws.min(pool.len()) {
            let i = (rng.next_u64() % pool.len() as u64) as usize;
            known.insert(pool.remove(i).to_owned());
        }
        Mind {
            legacy: false,
            known,
            notes: BTreeMap::new(),
        }
    }

    /// Adds the innate nodes a mind saved before they existed lacks.
    pub fn grant_innate(&mut self, graph: &Graph) {
        if self.legacy {
            return;
        }
        for n in graph.nodes().iter().filter(|n| n.innate) {
            self.known.insert(n.id.clone());
        }
    }

    #[must_use]
    pub fn knows(&self, id: &str) -> bool {
        self.legacy || self.known.contains(id)
    }

    /// Whether some known node unlocks the recipe with this `Item::id`.
    #[must_use]
    pub fn can_craft(&self, graph: &Graph, recipe_id: &str) -> bool {
        self.legacy
            || graph
                .nodes()
                .iter()
                .any(|n| self.knows(&n.id) && n.unlocks.recipes.iter().any(|r| r == recipe_id))
    }

    /// Whether some known node unlocks the ship repair `repair_id`.
    #[must_use]
    pub fn can_repair(&self, graph: &Graph, repair_id: &str) -> bool {
        self.legacy
            || graph
                .nodes()
                .iter()
                .any(|n| self.knows(&n.id) && n.unlocks.repairs.iter().any(|r| r == repair_id))
    }

    /// Whether every prerequisite of `id` is known.
    #[must_use]
    pub fn learnable(&self, graph: &Graph, id: &str) -> bool {
        graph.get(id).is_some_and(|n| {
            n.requires.iter().all(|r| self.knows(r))
                && (n.requires_any.is_empty() || n.requires_any.iter().any(|r| self.knows(r)))
        })
    }

    /// Doing something: adds experience and returns the nodes newly learnt.
    pub fn act(&mut self, graph: &Graph, kind: ActionKind, what: &str) -> Vec<String> {
        if self.legacy {
            return Vec::new();
        }
        for n in graph.nodes() {
            if self.known.contains(&n.id) {
                continue;
            }
            let gained: u32 = n
                .learn_by
                .iter()
                .filter(|l| l.action == kind && l.what == what)
                .map(|l| l.xp)
                .sum();
            if gained > 0 {
                let note = self.notes.entry(n.id.clone()).or_default();
                *note = (*note + gained).min(n.xp);
            }
        }
        self.settle(graph)
    }

    /// Studying an artefact that teaches `id`: all its experience at once,
    /// kept as notes if its prerequisites are still missing.
    pub fn study(&mut self, graph: &Graph, id: &str) -> Vec<String> {
        let Some(n) = graph.get(id) else {
            return Vec::new();
        };
        if self.knows(id) {
            return Vec::new();
        }
        self.notes.insert(n.id.clone(), n.xp.max(1));
        self.settle(graph)
    }

    /// Completes every node whose notes suffice, in dependency order.
    fn settle(&mut self, graph: &Graph) -> Vec<String> {
        // Completing one node may complete others that were waiting on it.
        let mut learnt = Vec::new();
        loop {
            let ready = graph.nodes().iter().find(|n| {
                !self.known.contains(&n.id)
                    && self.notes.get(&n.id).is_some_and(|&x| x >= n.xp.max(1))
                    && self.learnable(graph, &n.id)
            });
            let Some(n) = ready else { break };
            self.notes.remove(&n.id);
            self.known.insert(n.id.clone());
            learnt.push(n.id.clone());
        }
        learnt
    }
}

/// How a node shows in the knowledge screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Known,
    Noted {
        xp: u32,
        of: u32,
    },
    /// Not started, but within reach.
    Frontier,
}

/// One line of the knowledge screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub domain: String,
    pub title: String,
    pub state: RowState,
}

/// Domains in screen order.
pub const DOMAINS: [&str; 10] = [
    "survival",
    "materials",
    "metallurgy",
    "chemistry",
    "biology",
    "electronics",
    "energy",
    "optics",
    "computing",
    "athletics",
];

/// The knowledge screen: known, noted and frontier nodes, by domain then tier.
#[must_use]
pub fn rows(graph: &Graph, mind: &Mind) -> Vec<Row> {
    let mut out: Vec<Row> = graph
        .nodes()
        .iter()
        .filter_map(|n| {
            let state = if mind.knows(&n.id) {
                RowState::Known
            } else if let Some(&xp) = mind.notes.get(&n.id) {
                RowState::Noted { xp, of: n.xp }
            } else if mind.learnable(graph, &n.id) {
                RowState::Frontier
            } else {
                return None;
            };
            Some(Row {
                id: n.id.clone(),
                domain: n.domain.clone(),
                title: n.title.clone(),
                state,
            })
        })
        .collect();
    let domain = |d: &str| {
        DOMAINS
            .iter()
            .position(|x| *x == d)
            .unwrap_or(DOMAINS.len())
    };
    out.sort_by(|a, b| {
        (domain(&a.domain), graph.tier(&a.id), &a.id).cmp(&(
            domain(&b.domain),
            graph.tier(&b.id),
            &b.id,
        ))
    });
    out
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
        assert_eq!(Graph::embedded().nodes().len(), 32);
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
                    ActionKind::Move => {
                        let known = crate::moves::MoveId::ALL.iter().any(|m| m.id() == l.what)
                            || crate::moves::EVENTS.contains(&l.what.as_str());
                        assert!(known, "{}: no move or event {}", n.id, l.what);
                    }
                }
            }
        }
    }

    #[test]
    fn every_node_is_learnable_by_doing() {
        for n in Graph::embedded().nodes().iter().filter(|n| !n.innate) {
            // Moves repeat in seconds, so athletics may ask for more practice.
            let most = if n.domain == "athletics" { 20 } else { 10 };
            assert!((3..=most).contains(&n.xp), "{} xp {}", n.id, n.xp);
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

    #[test]
    fn athletics_basics_are_innate() {
        let m = Mind::starting(g(), Seed(3));
        assert!(m.knows("body_control"));
        assert!(!m.knows("flips"));
    }

    #[test]
    fn memories_ignore_athletics() {
        // The pool as it was before athletics existed: memories per seed stay put.
        for s in 0..64 {
            let survival = |id: &str| g().get(id).is_some_and(|n| n.domain == "survival");
            let mut pool: Vec<&str> = g()
                .nodes()
                .iter()
                .filter(|n| {
                    n.domain != "athletics" && !survival(&n.id) && prerequisites(n).all(survival)
                })
                .map(|n| n.id.as_str())
                .collect();
            let mut rng = Seed(s).derive("memories").rng();
            let draws = 2 + (rng.next_u64() % 2) as usize;
            let mut want = BTreeSet::new();
            for _ in 0..draws.min(pool.len()) {
                let i = (rng.next_u64() % pool.len() as u64) as usize;
                want.insert(pool.remove(i).to_owned());
            }
            let got: BTreeSet<String> = Mind::starting(g(), Seed(s))
                .known
                .into_iter()
                .filter(|id| {
                    g().get(id)
                        .is_some_and(|n| n.domain != "survival" && n.domain != "athletics")
                })
                .collect();
            assert_eq!(got, want, "seed {s}");
        }
    }

    #[test]
    fn grant_innate_migrates_old_minds() {
        let mut m = Mind::starting(g(), Seed(1));
        m.known.remove("body_control");
        m.grant_innate(g());
        assert!(m.knows("body_control"));
    }

    #[test]
    fn doing_learns_moves() {
        let mut m = Mind::starting(g(), Seed(5));
        let mut learnt = Vec::new();
        for _ in 0..20 {
            learnt.extend(m.act(g(), ActionKind::Move, "sprint_jump"));
        }
        assert!(m.knows("flips"), "{learnt:?}");
        assert!(DOMAINS.contains(&"athletics"));
    }

    #[test]
    fn every_move_node_exists() {
        for spec in crate::moves::MoveTable::embedded().iter() {
            if let Some(n) = &spec.node {
                assert!(g().get(n).is_some_and(|n| n.domain == "athletics"), "{n}");
            }
        }
    }

    fn g() -> &'static Graph {
        Graph::embedded()
    }

    #[test]
    fn starting_is_deterministic_and_seeded() {
        assert_eq!(Mind::starting(g(), Seed(7)), Mind::starting(g(), Seed(7)));
        let mut sets = BTreeSet::new();
        for s in 0..64 {
            let m = Mind::starting(g(), Seed(s));
            assert!(!m.legacy);
            for basic in ["fire", "shelter", "water_filtering"] {
                assert!(m.knows(basic), "seed {s} forgot {basic}");
            }
            assert!((6..=7).contains(&m.known.len()), "seed {s}: {:?}", m.known);
            sets.insert(m.known.clone());
        }
        assert!(sets.len() >= 2);
    }

    #[test]
    fn doing_teaches() {
        let mut m = knowing(&["fire", "shelter", "water_filtering"]);
        for (id, kind, what, per) in [
            ("ore_recognition", ActionKind::Dig, "basalt", 1),
            ("cultivation", ActionKind::Craft, "flask", 2),
        ] {
            assert!(!m.knows(id));
            let calls = g().get(id).unwrap().xp.div_ceil(per);
            for i in 1..=calls {
                let learnt = m.act(g(), kind, what);
                assert_eq!(learnt.contains(&id.to_owned()), i == calls, "{id} call {i}");
            }
            assert!(m.knows(id));
            assert!(!m.notes.contains_key(id));
        }
    }

    fn knowing(ids: &[&str]) -> Mind {
        Mind {
            legacy: false,
            known: ids.iter().map(|&s| s.to_owned()).collect(),
            notes: BTreeMap::new(),
        }
    }

    #[test]
    fn notes_complete_when_prerequisites_arrive() {
        let mut m = knowing(&["fire", "shelter"]);
        for _ in 0..8 {
            let learnt = m.act(g(), ActionKind::Dig, "quartz sand");
            assert!(
                !learnt.contains(&"ceramics".to_owned()),
                "no woodworking yet"
            );
        }
        assert_eq!(m.notes.get("ceramics"), Some(&6), "capped at its xp");
        let mut last = Vec::new();
        while !m.knows("woodworking") {
            last = m.act(g(), ActionKind::Dig, "wood");
        }
        assert!(last.contains(&"woodworking".to_owned()));
        assert!(last.contains(&"ceramics".to_owned()), "{last:?}");
        assert!(m.knows("ceramics"));
    }

    /// Whether a survivor with this mind can dig the material: bare hands,
    /// or a tool they know how to make.
    fn diggable(m: &Mind, what: &str) -> bool {
        use crate::craft::Item;
        use crate::matter::{Tool, dig_time};
        let tools = [
            Tool::Hands,
            Tool::Shovel,
            Tool::Pickaxe,
            Tool::Drill,
            Tool::Manipulator,
        ];
        (0..=255u8).map(Voxel).any(|v| {
            material(v).is_some_and(|mat| mat.name == what)
                && tools.iter().any(|&t| {
                    (t == Tool::Hands || m.can_craft(g(), &Item::Tool(t).id()))
                        && dig_time(t, v).is_some()
                })
        })
    }

    #[test]
    fn reading_rocks_starts_from_loose_ground() {
        // Sand and soil are on every kind of ground and dig by hand.
        let rocks = g().get("ore_recognition").unwrap();
        for what in ["quartz sand", "topsoil"] {
            assert!(rocks.learn_by.iter().any(|l| l.what == what), "{what}");
        }
        assert!(diggable(&knowing(&["fire"]), "quartz sand"));
        assert!(
            !diggable(&knowing(&["fire"]), "basalt"),
            "rock needs a pickaxe"
        );
    }

    #[test]
    fn every_start_reaches_every_node() {
        let all: BTreeSet<String> = g().nodes().iter().map(|n| n.id.clone()).collect();
        for s in 0..64 {
            let mut m = Mind::starting(g(), Seed(s));
            loop {
                let before = (m.known.clone(), m.notes.clone());
                for n in g().nodes() {
                    for l in &n.learn_by {
                        let possible = match l.action {
                            ActionKind::Dig => diggable(&m, &l.what),
                            ActionKind::Craft => m.can_craft(g(), &l.what),
                            // Moves and athletic events can always be done.
                            ActionKind::Move => true,
                        };
                        if possible {
                            m.act(g(), l.action, &l.what);
                        }
                    }
                }
                if (m.known.clone(), m.notes.clone()) == before {
                    break;
                }
            }
            assert_eq!(m.known, all, "seed {s} is stuck");
        }
    }

    #[test]
    fn crafting_is_gated() {
        let mut m = Mind::starting(g(), Seed(1));
        assert!(!m.can_craft(g(), "tool:pickaxe"));
        assert!(m.can_craft(g(), "flask"));
        for id in recipe_ids() {
            assert!(Mind::legacy().can_craft(g(), &id));
        }
        m.known.insert("iron_smelting".into());
        assert!(m.can_craft(g(), "tool:pickaxe"));
    }

    #[test]
    fn studying_without_prerequisites_keeps_notes() {
        let mut m = knowing(&["fire", "shelter", "water_filtering"]);
        assert!(m.study(g(), "iron_smelting").is_empty());
        assert_eq!(m.notes.get("iron_smelting"), Some(&8));
    }

    #[test]
    fn study_completes_when_possible() {
        let mut m = knowing(&["fire", "shelter", "water_filtering"]);
        assert_eq!(m.study(g(), "woodworking"), vec!["woodworking".to_owned()]);
        assert!(m.study(g(), "woodworking").is_empty(), "already known");
    }

    #[test]
    fn legacy_studies_nothing() {
        assert!(Mind::legacy().study(g(), "lasers").is_empty());
    }

    #[test]
    fn legacy_knows_everything_and_learns_nothing() {
        let mut m = Mind::legacy();
        assert!(m.knows("lasers") && m.knows("a node from a later version"));
        assert!(m.act(g(), ActionKind::Dig, "wood").is_empty());
        assert_eq!(rows(g(), &m).len(), g().nodes().len());
        assert!(rows(g(), &m).iter().all(|r| r.state == RowState::Known));
    }

    #[test]
    fn rows_show_known_noted_and_frontier_only() {
        let mut m = Mind::starting(g(), Seed(1));
        let find = |m: &Mind, id: &str| rows(g(), m).into_iter().find(|r| r.id == id);
        assert!(find(&m, "iron_smelting").is_none());
        if !m.knows("woodworking") {
            assert_eq!(find(&m, "woodworking").unwrap().state, RowState::Frontier);
            m.act(g(), ActionKind::Dig, "leaf litter");
            assert_eq!(
                find(&m, "woodworking").unwrap().state,
                RowState::Noted { xp: 1, of: 6 }
            );
        }
        let r = rows(g(), &m);
        assert_eq!(r[0].domain, "survival");
        let order: Vec<usize> = r
            .iter()
            .map(|r| DOMAINS.iter().position(|d| *d == r.domain).unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] <= w[1]));
    }
}
