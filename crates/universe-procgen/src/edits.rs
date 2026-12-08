//! Player changes layered over the generated world.
//!
//! Generation stays a pure function of the seed; [`Edits`] records only the
//! cells players changed, so it is small enough to save or gossip to peers.

use crate::city::WorldParams;
use crate::voxel::{CHUNK, Chunk, MATERIALS, Voxel};
use std::collections::HashMap;

const MAGIC: &[u8; 4] = b"UVED";
const VERSION: u8 = 1;
/// Magic, version and count.
const HEADER: usize = 9;
/// x, y, z and the voxel id.
const ENTRY: usize = 13;

/// Why saved edits could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("not a Universe edits file")]
    Magic,
    #[error("unsupported edits format version {0}")]
    Version(u8),
    #[error("edits file is truncated")]
    Truncated,
    #[error("edits file is corrupted (checksum mismatch)")]
    Checksum,
    #[error("unknown voxel material {0}")]
    Material(u8),
}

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

    /// Serialises the edits: `UVED`, a version byte, the count, then 13 bytes
    /// per cell (x, y, z as little-endian i32, voxel id), sorted so equal
    /// worlds give equal files, and a trailing FNV-1a checksum.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut cells: Vec<_> = self.cells.iter().collect();
        cells.sort_unstable_by_key(|(c, _)| **c);
        let mut out = Vec::with_capacity(HEADER + cells.len() * ENTRY + 8);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&(cells.len() as u32).to_le_bytes());
        for (cell, voxel) in cells {
            for c in cell {
                out.extend_from_slice(&c.to_le_bytes());
            }
            out.push(voxel.0);
        }
        let sum = universe_core::fnv1a64(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    /// Parses [`Edits::to_bytes`] output; rejects truncated or corrupted data.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.get(..4) != Some(MAGIC.as_slice()) {
            return Err(DecodeError::Magic);
        }
        let version = *bytes.get(4).ok_or(DecodeError::Truncated)?;
        if version != VERSION {
            return Err(DecodeError::Version(version));
        }
        let count = bytes
            .get(5..HEADER)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default()) as usize)
            .ok_or(DecodeError::Truncated)?;
        let body_len = count
            .checked_mul(ENTRY)
            .and_then(|n| n.checked_add(HEADER))
            .ok_or(DecodeError::Truncated)?;
        if bytes.len() != body_len + 8 {
            return Err(DecodeError::Truncated);
        }
        let (body, sum) = bytes.split_at(body_len);
        if universe_core::fnv1a64(body).to_le_bytes() != sum {
            return Err(DecodeError::Checksum);
        }
        let mut cells = HashMap::with_capacity(count);
        for entry in body[HEADER..].chunks_exact(ENTRY) {
            let int =
                |i: usize| i32::from_le_bytes([entry[i], entry[i + 1], entry[i + 2], entry[i + 3]]);
            let material = entry[12];
            if usize::from(material) >= MATERIALS {
                return Err(DecodeError::Material(material));
            }
            cells.insert([int(0), int(4), int(8)], Voxel(material));
        }
        Ok(Self { cells })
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
    fn edits_round_trip_through_bytes() {
        let mut e = Edits::default();
        e.set([1, 2, 3], Voxel::NEON);
        e.set([-40_000, 0, 77], Voxel::AIR);
        e.set([i32::MAX, i32::MIN, 5], Voxel::GLASS);
        let bytes = e.to_bytes();
        assert_eq!(&bytes[..4], b"UVED");
        assert_eq!(Edits::from_bytes(&bytes), Ok(e.clone()));
        assert_eq!(e.to_bytes(), bytes, "stable output");
        assert_eq!(
            Edits::from_bytes(&Edits::default().to_bytes()),
            Ok(Edits::default())
        );
    }

    #[test]
    fn damaged_files_are_rejected() {
        let mut e = Edits::default();
        e.set([1, 2, 3], Voxel::NEON);
        let good = e.to_bytes();
        assert_eq!(Edits::from_bytes(b"nope"), Err(DecodeError::Magic));
        assert_eq!(
            Edits::from_bytes(&good[..good.len() - 3]),
            Err(DecodeError::Truncated)
        );
        let mut flipped = good.clone();
        flipped[10] ^= 0x40;
        assert_eq!(Edits::from_bytes(&flipped), Err(DecodeError::Checksum));
        let mut future = good;
        future[4] = 99;
        assert_eq!(Edits::from_bytes(&future), Err(DecodeError::Version(99)));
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
