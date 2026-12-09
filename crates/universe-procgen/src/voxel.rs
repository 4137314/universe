//! Voxel chunks and parametric terrain.

use crate::noise::Fbm;
use universe_core::Seed;

/// Edge length of a cubic chunk, in voxels.
pub const CHUNK: usize = 32;

/// Number of voxel material ids, air included.
pub const MATERIALS: usize = 25;

/// A voxel's material id; `0` is empty space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Voxel(pub u8);

impl Voxel {
    pub const AIR: Voxel = Voxel(0);
    pub const ROCK: Voxel = Voxel(1);
    pub const SOIL: Voxel = Voxel(2);
    pub const SURFACE: Voxel = Voxel(3);
    pub const CRYSTAL: Voxel = Voxel(4);
    pub const CONCRETE: Voxel = Voxel(5);
    pub const PANEL: Voxel = Voxel(6);
    pub const GLASS: Voxel = Voxel(7);
    pub const NEON: Voxel = Voxel(8);
    pub const ASPHALT: Voxel = Voxel(9);
    pub const SAND: Voxel = Voxel(10);
    pub const SNOW: Voxel = Voxel(11);
    pub const ICE: Voxel = Voxel(12);
    pub const BASALT: Voxel = Voxel(13);
    pub const LAVA: Voxel = Voxel(14);
    pub const MOSS: Voxel = Voxel(15);
    pub const TRUNK: Voxel = Voxel(16);
    pub const LEAF: Voxel = Voxel(17);
    /// Crafting stations, placed by the player.
    pub const WORKBENCH: Voxel = Voxel(18);
    pub const FURNACE: Voxel = Voxel(19);
    pub const FABRICATOR: Voxel = Voxel(20);
    /// Artefacts left in the ruins (see [`crate::artefact`]).
    pub const BOOK: Voxel = Voxel(21);
    pub const DRIVE: Voxel = Voxel(22);
    pub const DEVICE: Voxel = Voxel(23);
    pub const TERMINAL: Voxel = Voxel(24);

    #[must_use]
    pub fn is_solid(self) -> bool {
        self.0 != 0
    }
}

/// Parameters for a planet's surface; every planet gets its own.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TerrainParams {
    pub base_height: f32,
    pub amplitude: f32,
    pub shape: Fbm,
    /// Fraction of rock surface voxels that become crystal outcrops.
    pub crystal_density: f32,
}

impl TerrainParams {
    /// Seeded parameters, so each planet looks different.
    #[must_use]
    pub fn for_planet(seed: Seed) -> Self {
        let mut rng = seed.derive("terrain-params").rng();
        Self {
            base_height: rng.range_f32(6.0, 14.0),
            amplitude: rng.range_f32(8.0, 40.0),
            shape: Fbm {
                octaves: 5,
                frequency: rng.range_f32(1.0 / 160.0, 1.0 / 48.0),
                lacunarity: 2.0,
                gain: rng.range_f32(0.4, 0.6),
            },
            crystal_density: rng.range_f32(0.0, 0.03),
        }
    }

    /// Surface height (the y of the top solid voxel) at world column `(x, z)`.
    #[must_use]
    pub fn height_at(&self, seed: Seed, x: i32, z: i32) -> i32 {
        let terrain = seed.derive("terrain");
        (self.base_height + self.amplitude * self.shape.sample(terrain, x as f32, z as f32)).floor()
            as i32
    }
}

/// A `CHUNK`³ block of voxels at an integer chunk coordinate.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub coord: [i32; 3],
    voxels: Vec<Voxel>,
}

impl Chunk {
    #[must_use]
    pub fn empty(coord: [i32; 3]) -> Self {
        Self {
            coord,
            voxels: vec![Voxel::AIR; CHUNK * CHUNK * CHUNK],
        }
    }

    fn index(x: usize, y: usize, z: usize) -> usize {
        (y * CHUNK + z) * CHUNK + x
    }

    /// Voxel at local coordinates; out-of-range reads are air.
    #[must_use]
    pub fn get(&self, x: i32, y: i32, z: i32) -> Voxel {
        let range = 0..CHUNK as i32;
        if range.contains(&x) && range.contains(&y) && range.contains(&z) {
            self.voxels[Self::index(x as usize, y as usize, z as usize)]
        } else {
            Voxel::AIR
        }
    }

    pub fn set(&mut self, x: usize, y: usize, z: usize, v: Voxel) {
        self.voxels[Self::index(x, y, z)] = v;
    }

    /// Generates a chunk of the world.
    #[must_use]
    pub fn generate(world: &crate::city::WorldParams, coord: [i32; 3]) -> Self {
        let mut chunk = Self::empty(coord);
        let size = CHUNK as i32;
        let mut column = [Voxel::AIR; CHUNK];
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let (wx, wz) = (coord[0] * size + x as i32, coord[2] * size + z as i32);
                world.column_voxels(wx, wz, coord[1] * size, &mut column);
                for (y, v) in column.iter().enumerate() {
                    chunk.set(x, y, z, *v);
                }
            }
        }
        chunk
    }

    /// Number of solid voxels.
    #[must_use]
    pub fn solid_count(&self) -> usize {
        self.voxels.iter().filter(|v| v.is_solid()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_chunks_are_empty() {
        let w = crate::city::WorldParams::new(Seed(5));
        assert_eq!(Chunk::generate(&w, [0, 10, 0]).solid_count(), 0);
    }

    #[test]
    fn terrain_height_is_deterministic() {
        let p = TerrainParams::for_planet(Seed(5));
        assert_eq!(p.height_at(Seed(5), 3, 4), p.height_at(Seed(5), 3, 4));
    }
}
