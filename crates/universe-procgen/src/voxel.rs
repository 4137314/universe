//! Voxel chunks and parametric terrain.

use crate::noise::Fbm;
use universe_core::Seed;

/// Edge length of a cubic chunk, in voxels.
pub const CHUNK: usize = 32;

/// Number of voxel material ids, air included.
pub const MATERIALS: usize = 10;

/// A voxel's material id; `0` is empty space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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

    /// Generates a heightmap terrain chunk.
    #[must_use]
    pub fn generate(seed: Seed, coord: [i32; 3], params: &TerrainParams) -> Self {
        let mut chunk = Self::empty(coord);
        let terrain = seed.derive("terrain");
        let size = CHUNK as i32;
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let wx = (coord[0] * size + x as i32) as f32;
                let wz = (coord[2] * size + z as i32) as f32;
                let h =
                    params.base_height + params.amplitude * params.shape.sample(terrain, wx, wz);
                let h = h.floor() as i32;
                let column = terrain.derive_coords([wx as i32, 0, wz as i32]);
                let crystal = column.rng().next_f32() < params.crystal_density;
                for y in 0..CHUNK {
                    let wy = coord[1] * size + y as i32;
                    let v = match h - wy {
                        d if d < 0 => {
                            if crystal && d == -1 {
                                Voxel::CRYSTAL
                            } else {
                                Voxel::AIR
                            }
                        }
                        0 => Voxel::SURFACE,
                        1..=3 => Voxel::SOIL,
                        _ => Voxel::ROCK,
                    };
                    chunk.set(x, y, z, v);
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
    fn generation_is_deterministic() {
        let p = TerrainParams::for_planet(Seed(5));
        assert_eq!(
            Chunk::generate(Seed(5), [0, 0, 0], &p),
            Chunk::generate(Seed(5), [0, 0, 0], &p)
        );
    }

    #[test]
    fn ground_chunk_has_surface_and_sky() {
        let p = TerrainParams::for_planet(Seed(5));
        let c = Chunk::generate(Seed(5), [0, 0, 0], &p);
        let n = c.solid_count();
        assert!(n > 0 && n < CHUNK * CHUNK * CHUNK);
        assert_eq!(Chunk::generate(Seed(5), [0, 10, 0], &p).solid_count(), 0);
    }

    #[test]
    fn height_at_matches_generated_surface() {
        let p = TerrainParams::for_planet(Seed(5));
        let c = Chunk::generate(Seed(5), [0, 0, 0], &p);
        let h = p.height_at(Seed(5), 3, 4);
        assert!((0..CHUNK as i32).contains(&h));
        assert_eq!(c.get(3, h, 4), Voxel::SURFACE);
        assert!(!c.get(3, h + 2, 4).is_solid());
    }
}
