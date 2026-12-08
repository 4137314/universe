//! Player changes layered over the generated world.
//!
//! Generation stays a pure function of the seed; [`Edits`] records only the
//! cells players changed, so it is small enough to save or gossip to peers.

use crate::city::WorldParams;
use crate::voxel::{CHUNK, Chunk, Voxel};
use std::collections::HashMap;

/// Cells changed by players, keyed by world coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edits {
    cells: HashMap<[i32; 3], Voxel>,
}

impl Edits {
    /// Sets a cell; returns the chunks whose meshes it affects.
    pub fn set(&mut self, cell: [i32; 3], voxel: Voxel) -> Vec<[i32; 3]> {
        self.cells.insert(cell, voxel);
        let n = CHUNK as i32;
        // Per axis: the owning chunk, plus the neighbour across a border face.
        let axes: [Vec<i32>; 3] = cell.map(|c| {
            let (chunk, local) = (c.div_euclid(n), c.rem_euclid(n));
            match local {
                0 => vec![chunk - 1, chunk],
                l if l == n - 1 => vec![chunk, chunk + 1],
                _ => vec![chunk],
            }
        });
        let mut out = Vec::new();
        for &x in &axes[0] {
            for &y in &axes[1] {
                for &z in &axes[2] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    /// The voxel at a cell, edits first, then generation.
    #[must_use]
    pub fn voxel_at(&self, world: &WorldParams, cell: [i32; 3]) -> Voxel {
        self.cells
            .get(&cell)
            .copied()
            .unwrap_or_else(|| world.voxel_at(cell[0], cell[1], cell[2]))
    }

    /// Applies the edits that fall inside `chunk`.
    pub fn apply(&self, chunk: &mut Chunk) {
        let n = CHUNK as i32;
        for (cell, &voxel) in &self.cells {
            if (0..3).all(|a| cell[a].div_euclid(n) == chunk.coord[a]) {
                let [x, y, z] = cell.map(|c| c.rem_euclid(n) as usize);
                chunk.set(x, y, z, voxel);
            }
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_core::Seed;

    #[test]
    fn edits_override_generation() {
        let w = WorldParams::new(Seed(1));
        let mut e = Edits::default();
        let cell = [3, 200, 4];
        assert_eq!(e.voxel_at(&w, cell), Voxel::AIR);
        e.set(cell, Voxel::PANEL);
        assert_eq!(e.voxel_at(&w, cell), Voxel::PANEL);
        e.set(cell, Voxel::AIR);
        assert_eq!(e.voxel_at(&w, cell), Voxel::AIR);
    }

    #[test]
    fn chunks_include_edits() {
        let w = WorldParams::new(Seed(1));
        let mut e = Edits::default();
        e.set([-1, 40, 33], Voxel::NEON);
        let mut c = Chunk::generate(&w, [-1, 1, 1]);
        e.apply(&mut c);
        assert_eq!(c.get(31, 8, 1), Voxel::NEON);
    }

    #[test]
    fn border_edits_touch_neighbour_chunks() {
        let mut e = Edits::default();
        let mut inner = e.set([5, 5, 5], Voxel::ROCK);
        inner.sort_unstable();
        assert_eq!(inner, vec![[0, 0, 0]]);
        let mut corner = e.set([0, 31, 63], Voxel::ROCK);
        corner.sort_unstable();
        assert_eq!(
            corner,
            vec![
                [-1, 0, 1],
                [-1, 0, 2],
                [-1, 1, 1],
                [-1, 1, 2],
                [0, 0, 1],
                [0, 0, 2],
                [0, 1, 1],
                [0, 1, 2]
            ]
        );
    }
}
