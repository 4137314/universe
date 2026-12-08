//! Seeded cyberpunk districts on top of the terrain.
//!
//! [`WorldParams::voxel_at`] is the single source of truth for what occupies a
//! world cell: chunk generation, collision and spawning all read it, so every
//! peer agrees on the world without exchanging it.

use crate::voxel::{TerrainParams, Voxel};
use universe_core::Seed;

/// Street grid and tower parameters for a planet's cities.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CityParams {
    /// Size of a city block (street included), in voxels.
    pub block: i32,
    /// Street width, in voxels.
    pub street: i32,
    /// Height of one floor, in voxels.
    pub floor_height: i32,
    pub min_floors: i32,
    pub max_floors: i32,
    /// Fraction of the surface covered by cities, in `[0, 1]`.
    pub density: f32,
}

impl CityParams {
    #[must_use]
    pub fn for_planet(seed: Seed) -> Self {
        let mut rng = seed.derive("city-params").rng();
        let min_floors = 3 + (rng.next_u64() % 4) as i32;
        Self {
            block: 24 + (rng.next_u64() % 17) as i32,
            street: 8,
            floor_height: 4,
            min_floors,
            max_floors: min_floors + 8 + (rng.next_u64() % 10) as i32,
            density: rng.range_f32(0.45, 0.7),
        }
    }
}

/// Fraction of plots left empty as plazas.
const PLAZA_CHANCE: f32 = 0.15;
/// Low frequency of the district mask: districts span a few hundred voxels.
const DISTRICT_FREQUENCY: f32 = 1.0 / 320.0;

/// What a column contains; computed once per column, queried per voxel.
#[derive(Debug, Clone, Copy)]
enum Column {
    Wild { height: i32, crystal: bool },
    City { ground: i32, cell: Cell },
}

#[derive(Debug, Clone, Copy)]
enum Cell {
    Street {
        lane: bool,
    },
    Sidewalk,
    Tower {
        top: i32,
        edge: bool,
        corner: bool,
        pillar: bool,
        floor: i32,
    },
}

/// Everything that defines a planet's voxels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldParams {
    pub seed: Seed,
    pub terrain: TerrainParams,
    pub city: CityParams,
}

impl WorldParams {
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self {
            seed,
            terrain: TerrainParams::for_planet(seed),
            city: CityParams::for_planet(seed),
        }
    }

    /// Whether a column belongs to a city district.
    #[must_use]
    pub fn in_city(&self, x: i32, z: i32) -> bool {
        let mask = crate::noise::Fbm {
            octaves: 3,
            frequency: DISTRICT_FREQUENCY,
            lacunarity: 2.0,
            gain: 0.5,
        };
        mask.sample(self.seed.derive("districts"), x as f32, z as f32) > 1.0 - self.city.density
    }

    fn column(&self, x: i32, z: i32) -> Column {
        if !self.in_city(x, z) {
            let height = self.terrain.height_at(self.seed, x, z);
            let rng_seed = self.seed.derive("terrain").derive_coords([x, 0, z]);
            let crystal = rng_seed.rng().next_f32() < self.terrain.crystal_density;
            return Column::Wild { height, crystal };
        }
        let c = &self.city;
        let ground = self.terrain.base_height.floor() as i32;
        let (bx, bz) = (x.rem_euclid(c.block), z.rem_euclid(c.block));
        let cell = if bx < c.street || bz < c.street {
            // Glowing lane markers, dashed, down the middle of each street.
            let lane = (bx == c.street / 2 && bz >= c.street && z.rem_euclid(6) < 3)
                || (bz == c.street / 2 && bx >= c.street && x.rem_euclid(6) < 3);
            Cell::Street { lane }
        } else {
            let plot = self.seed.derive("plots").derive_coords([
                x.div_euclid(c.block),
                0,
                z.div_euclid(c.block),
            ]);
            let mut rng = plot.rng();
            let (lo, hi) = (c.street + 1, c.block - 2);
            let inside = (lo..=hi).contains(&bx) && (lo..=hi).contains(&bz);
            if !inside || rng.next_f32() < PLAZA_CHANCE {
                Cell::Sidewalk
            } else {
                let floors = c.min_floors
                    + (rng.next_u64() % (c.max_floors - c.min_floors + 1) as u64) as i32;
                let edge_x = bx == lo || bx == hi;
                let edge_z = bz == lo || bz == hi;
                let along = if edge_x { bz } else { bx };
                Cell::Tower {
                    top: ground + floors * c.floor_height,
                    edge: edge_x || edge_z,
                    corner: edge_x && edge_z,
                    // Facade pillars every 4 cells along the wall.
                    pillar: (along - lo).rem_euclid(4) == 0,
                    floor: c.floor_height,
                }
            }
        };
        Column::City { ground, cell }
    }

    /// The voxel at a world cell.
    #[must_use]
    pub fn voxel_at(&self, x: i32, y: i32, z: i32) -> Voxel {
        self.column(x, z).voxel(y)
    }

    /// The y of the top solid voxel of a column.
    #[must_use]
    pub fn surface_at(&self, x: i32, z: i32) -> i32 {
        match self.column(x, z) {
            Column::Wild { height, crystal } => height + i32::from(crystal),
            Column::City {
                ground,
                cell: Cell::Tower { top, .. },
            } => top.max(ground),
            Column::City { ground, .. } => ground,
        }
    }

    /// The nearest street column to `(x, z)` within `radius` (Chebyshev rings),
    /// or `None` when no city is that close.
    #[must_use]
    pub fn street_near(&self, x: i32, z: i32, radius: i32) -> Option<(i32, i32)> {
        // Streets are `street` (8) wide, so a stride of 4 cannot step over one.
        const STRIDE: i32 = 4;
        let is_street = |cx: i32, cz: i32| {
            matches!(
                self.column(cx, cz),
                Column::City {
                    cell: Cell::Street { lane: false },
                    ..
                }
            )
        };
        if is_street(x, z) {
            return Some((x, z));
        }
        for r in (STRIDE..=radius).step_by(STRIDE as usize) {
            for t in (-r..r).step_by(STRIDE as usize) {
                for (cx, cz) in [
                    (x + t, z - r),
                    (x + r, z + t),
                    (x - t, z + r),
                    (x - r, z - t),
                ] {
                    if is_street(cx, cz) {
                        return Some((cx, cz));
                    }
                }
            }
        }
        None
    }

    /// Fills a vertical run of cells of one column (used by chunk generation).
    pub(crate) fn column_voxels(&self, x: i32, z: i32, y0: i32, out: &mut [Voxel]) {
        let column = self.column(x, z);
        for (i, v) in out.iter_mut().enumerate() {
            *v = column.voxel(y0 + i as i32);
        }
    }
}

impl Column {
    fn voxel(self, y: i32) -> Voxel {
        match self {
            Column::Wild { height, crystal } => match height - y {
                -1 if crystal => Voxel::CRYSTAL,
                d if d < 0 => Voxel::AIR,
                0 => Voxel::SURFACE,
                1..=3 => Voxel::SOIL,
                _ => Voxel::ROCK,
            },
            Column::City { ground, cell } => {
                if y < ground - 6 {
                    return Voxel::ROCK;
                }
                if y < ground {
                    return Voxel::CONCRETE;
                }
                match cell {
                    Cell::Street { lane } if y == ground => {
                        if lane {
                            Voxel::NEON
                        } else {
                            Voxel::ASPHALT
                        }
                    }
                    Cell::Sidewalk if y == ground => Voxel::CONCRETE,
                    Cell::Tower {
                        top,
                        edge,
                        corner,
                        pillar,
                        floor,
                    } if y <= top => {
                        let level = y - ground;
                        let storey = level / floor;
                        let slab = level.rem_euclid(floor) == 0;
                        if y == top {
                            if edge { Voxel::NEON } else { Voxel::PANEL }
                        } else if !edge {
                            Voxel::PANEL
                        } else if corner {
                            Voxel::CONCRETE
                        } else if slab {
                            // A neon band every third storey.
                            if storey % 3 == 2 {
                                Voxel::NEON
                            } else {
                                Voxel::PANEL
                            }
                        } else if pillar {
                            Voxel::PANEL
                        } else {
                            Voxel::GLASS
                        }
                    }
                    _ => Voxel::AIR,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::{CHUNK, Chunk};

    /// Columns on a spiral-free grid around the origin, enough to cross districts.
    fn columns() -> impl Iterator<Item = (i32, i32)> {
        (-40..40).flat_map(|i| (-40..40).map(move |j| (i * 7, j * 7)))
    }

    #[test]
    fn city_is_deterministic() {
        let (a, b) = (WorldParams::new(Seed(9)), WorldParams::new(Seed(9)));
        assert_eq!(
            Chunk::generate(&a, [1, 0, -2]),
            Chunk::generate(&b, [1, 0, -2])
        );
    }

    #[test]
    fn streets_are_asphalt() {
        for seed in 1..=8 {
            let w = WorldParams::new(Seed(seed));
            let found = columns().any(|(x, z)| {
                let y = w.surface_at(x, z);
                w.voxel_at(x, y, z) == Voxel::ASPHALT
            });
            assert!(found, "seed {seed} has no street");
        }
    }

    #[test]
    fn towers_have_windows_and_neon() {
        let w = WorldParams::new(Seed(4));
        let column_has = |x: i32, z: i32, v: Voxel| (0..160).any(|y| w.voxel_at(x, y, z) == v);
        assert!(columns().any(|(x, z)| column_has(x, z, Voxel::GLASS)));
        assert!(columns().any(|(x, z)| column_has(x, z, Voxel::NEON)));
    }

    #[test]
    fn surface_matches_voxels() {
        for seed in [1, 2, 3] {
            let w = WorldParams::new(Seed(seed));
            for (x, z) in columns().step_by(16) {
                let y = w.surface_at(x, z);
                assert!(w.voxel_at(x, y, z).is_solid(), "seed {seed} ({x},{y},{z})");
                assert!(
                    !w.voxel_at(x, y + 1, z).is_solid(),
                    "seed {seed} ({x},{},{z})",
                    y + 1
                );
            }
        }
    }

    #[test]
    fn terrain_outside_cities() {
        let w = WorldParams::new(Seed(2));
        let (x, z) = columns()
            .find(|&(x, z)| !w.in_city(x, z))
            .expect("some wilderness");
        let h = w.terrain.height_at(w.seed, x, z);
        assert!(
            w.surface_at(x, z) == h || w.surface_at(x, z) == h + 1,
            "crystal or ground"
        );
        assert_eq!(w.voxel_at(x, h, z), Voxel::SURFACE);
    }

    #[test]
    fn street_near_finds_asphalt() {
        for seed in 1..=8 {
            let w = WorldParams::new(Seed(seed));
            let (x, z) = w.street_near(0, 0, 2048).expect("a street within 2 km");
            assert_eq!(
                w.voxel_at(x, w.surface_at(x, z), z),
                Voxel::ASPHALT,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn chunk_generate_matches_voxel_at() {
        let w = WorldParams::new(Seed(6));
        let c = Chunk::generate(&w, [-1, 0, 2]);
        let n = CHUNK as i32;
        for (x, y, z) in [(0, 0, 0), (5, 9, 17), (31, 20, 31), (12, 13, 3)] {
            assert_eq!(c.get(x, y, z), w.voxel_at(-n + x, y, 2 * n + z));
        }
    }
}
