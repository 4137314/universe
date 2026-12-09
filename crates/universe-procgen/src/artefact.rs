//! Artefacts left in the ruins: books, data drives, devices and terminals.
//! Each teaches one node of the knowledge map, chosen from the world seed and
//! the cell it lies in, so every peer finds the same library.

use universe_core::Seed;

use crate::knowledge::Graph;
use crate::voxel::Voxel;

/// What an artefact is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Read in place.
    Book,
    /// Read on a wrist computer.
    Drive,
    /// Dismantled at a workbench.
    Device,
    /// Fixed; read on site with a wrist computer.
    Terminal,
}

impl Kind {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Kind::Book => "book",
            Kind::Drive => "data drive",
            Kind::Device => "device",
            Kind::Terminal => "terminal",
        }
    }
}

/// The artefact a voxel is, if any.
#[must_use]
pub fn kind(v: Voxel) -> Option<Kind> {
    match v {
        Voxel::BOOK => Some(Kind::Book),
        Voxel::DRIVE => Some(Kind::Drive),
        Voxel::DEVICE => Some(Kind::Device),
        Voxel::TERMINAL => Some(Kind::Terminal),
        _ => None,
    }
}

/// Seconds of reading to learn from an artefact (devices are dismantled).
#[must_use]
pub fn study_seconds(k: Kind) -> f32 {
    match k {
        Kind::Book => 6.0,
        Kind::Drive => 4.0,
        Kind::Terminal => 8.0,
        Kind::Device => 0.0,
    }
}

/// The node an artefact at `cell` teaches: past the survival basics, never
/// a root, the same for every peer.
///
/// # Panics
/// If the graph has no such node (the embedded one always has).
#[must_use]
pub fn teaches(graph: &Graph, seed: Seed, cell: [i32; 3]) -> &str {
    let pool: Vec<&str> = graph
        .nodes()
        .iter()
        .filter(|n| n.domain != "survival" && graph.tier(&n.id) >= 1)
        .map(|n| n.id.as_str())
        .collect();
    let roll = seed.derive("artefact").derive_coords(cell).rng().next_u64();
    pool[(roll % pool.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matter::{Tool, dig_time, yields};

    #[test]
    fn artefacts_teach_real_nodes() {
        let g = Graph::embedded();
        for i in 0..64 {
            let cell = [i * 13 - 400, 30, 977 - i * 7];
            let id = teaches(g, Seed(5), cell);
            assert_eq!(id, teaches(g, Seed(5), cell));
            let n = g.get(id).expect("a real node");
            assert_ne!(n.domain, "survival");
            assert!(g.tier(id) >= 1, "{id}");
        }
    }

    #[test]
    fn artefact_kinds_round_trip() {
        for v in [Voxel::BOOK, Voxel::DRIVE, Voxel::DEVICE, Voxel::TERMINAL] {
            assert!(kind(v).is_some());
        }
        assert_eq!(kind(Voxel::ROCK), None);
        assert_eq!(kind(Voxel::BOOK), Some(Kind::Book));
        assert!(study_seconds(Kind::Book) > 0.0);
    }

    #[test]
    fn artefact_materials_dig_by_hand() {
        for v in [Voxel::BOOK, Voxel::DRIVE, Voxel::DEVICE, Voxel::TERMINAL] {
            assert!(dig_time(Tool::Hands, v).is_some(), "{v:?}");
            assert!(!yields(v).is_empty(), "{v:?}");
        }
    }
}
