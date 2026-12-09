//! Seeded cyberpunk districts on top of the terrain.
//!
//! [`WorldParams::voxel_at`] is the single source of truth for what occupies a
//! world cell: chunk generation, collision and spawning all read it, so every
//! peer agrees on the world without exchanging it.

use crate::biome::{Biome, Planet};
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

/// Width of the band, in district-mask units, over which wild terrain eases
/// down to city level, so districts are not sunk in cliff-walled basins.
const EDGE_BLEND: f32 = 0.15;
/// Lakes (ice, lava) fill wild terrain below this fraction of the relief.
const LAKE_LEVEL: f32 = 0.3;
/// Trees stand at most one per `TREE_CELL`² cell.
const TREE_CELL: i32 = 7;

/// What a column contains; computed once per column, queried per voxel.
#[derive(Debug, Clone, Copy)]
enum Column {
    Wild(Wild),
    City { ground: i32, cell: Cell },
}

/// A wilderness column, bottom to top: rock, `under`, `top`, then liquid up to
/// `fill`, a trunk up to `trunk`, leaves over `leaves` and crystal pillars.
#[derive(Debug, Clone, Copy)]
struct Wild {
    height: i32,
    top: Voxel,
    under: Voxel,
    liquid: Voxel,
    fill: i32,
    crystal: i32,
    trunk: i32,
    leaves: (i32, i32),
}

impl Wild {
    fn surface(&self) -> i32 {
        let mut s = self.height.max(self.fill).max(self.height + self.crystal);
        s = s.max(self.trunk);
        if self.leaves.0 <= self.leaves.1 {
            s = s.max(self.leaves.1);
        }
        s
    }
}

/// Ground, subsoil, lake liquid and tree chance of a biome.
fn biome_materials(biome: Biome) -> (Voxel, Voxel, Option<Voxel>, f32) {
    match biome {
        Biome::Plains => (Voxel::SURFACE, Voxel::SOIL, None, 0.08),
        Biome::Desert => (Voxel::SAND, Voxel::SAND, None, 0.0),
        Biome::Tundra => (Voxel::SNOW, Voxel::SOIL, Some(Voxel::ICE), 0.03),
        Biome::Glacier => (Voxel::SNOW, Voxel::ICE, Some(Voxel::ICE), 0.0),
        Biome::Jungle => (Voxel::MOSS, Voxel::SOIL, None, 0.75),
        Biome::Volcanic => (Voxel::BASALT, Voxel::BASALT, Some(Voxel::LAVA), 0.0),
        Biome::CrystalField => (Voxel::ROCK, Voxel::ROCK, None, 0.0),
    }
}

#[derive(Debug, Clone, Copy)]
enum Cell {
    Street {
        lane: bool,
    },
    Sidewalk {
        /// Lying on the pavement; air if none.
        artefact: Voxel,
    },
    Tower {
        /// Non-zero for a ruin: a per-column hash deciding what broke.
        ruin: u64,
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
    pub planet: Planet,
    pub terrain: TerrainParams,
    pub city: CityParams,
    /// 1: intact cities (worlds saved before the crash story); 2: ruins
    /// with artefacts. Part of the seed contract: peers must agree on it.
    pub generation: u8,
}

/// Chance that a sidewalk or plaza column holds an artefact (generation 2).
const ARTEFACT_CHANCE: f32 = 0.006;

impl WorldParams {
    /// A world of the first generation (intact cities).
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self::with_generation(seed, 1)
    }

    #[must_use]
    pub fn with_generation(seed: Seed, generation: u8) -> Self {
        Self {
            seed,
            planet: Planet::for_seed(seed),
            terrain: TerrainParams::for_planet(seed),
            city: CityParams::for_planet(seed),
            generation,
        }
    }

    fn ruined(&self) -> bool {
        self.generation >= 2
    }

    /// The artefact lying on a sidewalk column, or air.
    #[must_use]
    pub fn artefact_at(&self, x: i32, z: i32) -> Voxel {
        self.artefact(x, z)
    }

    fn artefact(&self, x: i32, z: i32) -> Voxel {
        if !self.ruined() {
            return Voxel::AIR;
        }
        let mut rng = self.seed.derive("artefacts").derive_coords([x, 0, z]).rng();
        let chance = ARTEFACT_CHANCE * crate::scenario::Scenario::of(self.seed).artefacts();
        if rng.next_f32() >= chance {
            return Voxel::AIR;
        }
        match rng.next_f32() {
            k if k < 0.45 => Voxel::BOOK,
            k if k < 0.80 => Voxel::DEVICE,
            k if k < 0.95 => Voxel::DRIVE,
            _ => Voxel::TERMINAL,
        }
    }

    fn district_mask(&self, x: i32, z: i32) -> f32 {
        let mask = crate::noise::Fbm {
            octaves: 3,
            frequency: DISTRICT_FREQUENCY,
            lacunarity: 2.0,
            gain: 0.5,
        };
        mask.sample(self.seed.derive("districts"), x as f32, z as f32)
    }

    /// Whether a column belongs to a city district.
    #[must_use]
    pub fn in_city(&self, x: i32, z: i32) -> bool {
        self.district_mask(x, z) > 1.0 - self.city.density
    }

    fn city_ground(&self) -> i32 {
        self.terrain.base_height.floor() as i32
    }

    /// Ground height of a wild column, eased towards city level near districts.
    #[must_use]
    pub fn wild_height(&self, x: i32, z: i32) -> i32 {
        let ground = self.city_ground();
        let h = self.terrain.height_at(self.seed, x, z);
        let s = ((1.0 - self.city.density - self.district_mask(x, z)) / EDGE_BLEND).clamp(0.0, 1.0);
        let k = s * s * (3.0 - 2.0 * s);
        ground + ((h - ground) as f32 * k).round() as i32
    }

    fn lake_level(&self) -> i32 {
        (self.terrain.base_height + self.terrain.amplitude * LAKE_LEVEL).floor() as i32
    }

    fn wild(&self, x: i32, z: i32) -> Wild {
        let height = self.wild_height(x, z);
        let biome = self.planet.biome_at(self.seed, x, z);
        let (top, under, liquid, _) = biome_materials(biome);
        let mut w = Wild {
            height,
            top,
            under,
            liquid: liquid.unwrap_or(Voxel::AIR),
            fill: height,
            crystal: 0,
            trunk: i32::MIN,
            leaves: (0, -1),
        };
        if liquid.is_some() && height < self.lake_level() {
            w.fill = self.lake_level();
            return w;
        }
        self.grow_trees(x, z, &mut w);
        if w.trunk == i32::MIN {
            let mut rng = self.seed.derive("terrain").derive_coords([x, 0, z]).rng();
            let (chance, tallest) = if biome == Biome::CrystalField {
                (0.08, 5)
            } else {
                (self.terrain.crystal_density, 1)
            };
            if rng.next_f32() < chance {
                w.crystal = 1 + (rng.next_u64() % tallest) as i32;
            }
        }
        w
    }

    /// Trunk and canopy of any tree within reach of column `(x, z)`.
    fn grow_trees(&self, x: i32, z: i32, w: &mut Wild) {
        const REACH: i32 = 2;
        let cells = |v: i32| (v - REACH).div_euclid(TREE_CELL)..=(v + REACH).div_euclid(TREE_CELL);
        for cx in cells(x) {
            for cz in cells(z) {
                let mut rng = self.seed.derive("trees").derive_coords([cx, 0, cz]).rng();
                let tx = cx * TREE_CELL + 1 + (rng.next_u64() % 5) as i32;
                let tz = cz * TREE_CELL + 1 + (rng.next_u64() % 5) as i32;
                let roll = rng.next_f32();
                let trunk_height = 4 + (rng.next_u64() % 4) as i32;
                let d2 = (tx - x).pow(2) + (tz - z).pow(2);
                if d2 > 5 || self.in_city(tx, tz) {
                    continue;
                }
                let (_, _, liquid, chance) =
                    biome_materials(self.planet.biome_at(self.seed, tx, tz));
                let ground = self.wild_height(tx, tz);
                if roll >= chance || (liquid.is_some() && ground < self.lake_level()) {
                    continue;
                }
                let crown = ground + trunk_height;
                let span = match d2 {
                    0 => {
                        w.trunk = w.trunk.max(crown - 1);
                        (crown, crown + 1)
                    }
                    1 | 2 => (crown - 1, crown + 1),
                    _ => (crown - 1, crown),
                };
                w.leaves = if w.leaves.0 > w.leaves.1 {
                    span
                } else {
                    (w.leaves.0.min(span.0), w.leaves.1.max(span.1))
                };
            }
        }
    }

    fn column(&self, x: i32, z: i32) -> Column {
        if !self.in_city(x, z) {
            return Column::Wild(self.wild(x, z));
        }
        let c = &self.city;
        let ground = self.city_ground();
        let (bx, bz) = (x.rem_euclid(c.block), z.rem_euclid(c.block));
        let cell = if bx < c.street || bz < c.street {
            // Glowing lane markers, dashed, down the middle of each street.
            let lane = (bx == c.street / 2 && bz >= c.street && z.rem_euclid(6) < 3)
                || (bz == c.street / 2 && bx >= c.street && x.rem_euclid(6) < 3);
            Cell::Street {
                lane: lane && !self.ruined(),
            }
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
                Cell::Sidewalk {
                    artefact: self.artefact(x, z),
                }
            } else {
                let floors = c.min_floors
                    + (rng.next_u64() % (c.max_floors - c.min_floors + 1) as u64) as i32;
                let edge_x = bx == lo || bx == hi;
                let edge_z = bz == lo || bz == hi;
                let along = if edge_x { bz } else { bx };
                Cell::Tower {
                    ruin: if self.ruined() {
                        universe_core::splitmix64(
                            self.seed.derive("ruins").derive_coords([x, 0, z]).0,
                        ) | 1
                    } else {
                        0
                    },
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
            Column::Wild(w) => w.surface(),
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
            Column::Wild(w) => match w.height - y {
                0 => w.top,
                1..=3 => w.under,
                d if d > 3 => Voxel::ROCK,
                _ if y <= w.fill => w.liquid,
                _ if y <= w.trunk => Voxel::TRUNK,
                _ if (w.leaves.0..=w.leaves.1).contains(&y) => Voxel::LEAF,
                _ if y <= w.height + w.crystal => Voxel::CRYSTAL,
                _ => Voxel::AIR,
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
                    Cell::Sidewalk { .. } if y == ground => Voxel::CONCRETE,
                    Cell::Sidewalk { artefact } if y == ground + 1 => artefact,
                    Cell::Tower {
                        ruin,
                        top,
                        edge,
                        corner,
                        pillar,
                        floor,
                    } if y <= top => {
                        let level = y - ground;
                        let storey = level / floor;
                        let slab = level.rem_euclid(floor) == 0;
                        // Ruins: most lights dead, a pane in four broken.
                        let roll = |k: i32| universe_core::splitmix64(ruin ^ k as u64);
                        let dark = |k: i32| ruin != 0 && roll(k) % 10 != 0;
                        if y == top {
                            if edge && !dark(-1) {
                                Voxel::NEON
                            } else {
                                Voxel::PANEL
                            }
                        } else if !edge {
                            Voxel::PANEL
                        } else if corner {
                            Voxel::CONCRETE
                        } else if slab {
                            // A neon band every third storey.
                            if storey % 3 == 2 && !dark(storey) {
                                Voxel::NEON
                            } else {
                                Voxel::PANEL
                            }
                        } else if pillar {
                            Voxel::PANEL
                        } else if ruin != 0 && roll(storey + 1000) % 4 == 0 {
                            Voxel::AIR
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
    use crate::biome::{Biome, PlanetKind};
    use crate::voxel::{CHUNK, Chunk};

    /// Columns on a spiral-free grid around the origin, enough to cross districts.
    fn columns() -> impl Iterator<Item = (i32, i32)> {
        (-40..40).flat_map(|i| (-40..40).map(move |j| (i * 7, j * 7)))
    }

    #[test]
    fn generation_one_is_unchanged() {
        for seed in [1, 9, 42, 77] {
            let (a, b) = (
                WorldParams::new(Seed(seed)),
                WorldParams::with_generation(Seed(seed), 1),
            );
            assert_eq!(a, b);
            for c in [
                [0, 0, 0],
                [1, 0, -2],
                [-3, 0, 4],
                [5, 1, 5],
                [-6, 0, -6],
                [2, -1, 7],
            ] {
                assert_eq!(Chunk::generate(&a, c), Chunk::generate(&b, c));
            }
        }
    }

    #[test]
    fn ruins_have_artefacts_and_fewer_lights() {
        let mut found = false;
        let mut totals = (0, 0);
        for seed in 1..=8 {
            let (old, ruin) = (
                WorldParams::new(Seed(seed)),
                WorldParams::with_generation(Seed(seed), 2),
            );
            let neon = |w: &WorldParams| {
                columns()
                    .filter(|&(x, z)| w.in_city(x, z))
                    .map(|(x, z)| {
                        (0..=w.surface_at(x, z) + 1)
                            .filter(|&y| w.voxel_at(x, y, z) == Voxel::NEON)
                            .count()
                    })
                    .sum::<usize>()
            };
            let (o, r) = (neon(&old), neon(&ruin));
            assert!(r <= o, "seed {seed}: {r} > {o}");
            totals.0 += o;
            totals.1 += r;
            found |= (-400..400).any(|x| {
                (-400..400).step_by(3).any(|z| {
                    let y = ruin.surface_at(x, z) + 1;
                    crate::artefact::kind(ruin.voxel_at(x, y, z)).is_some()
                        || crate::artefact::kind(ruin.voxel_at(x, y - 1, z)).is_some()
                })
            });
            assert!(
                !columns().any(|(x, z)| {
                    let y = old.surface_at(x, z) + 1;
                    crate::artefact::kind(old.voxel_at(x, y, z)).is_some()
                }),
                "generation 1 has no artefacts"
            );
        }
        assert!(found, "no artefact in eight ruined worlds");
        assert!(
            totals.1 * 2 < totals.0,
            "ruins keep most lights: {totals:?}"
        );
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
        let h = w.wild_height(x, z);
        let (top, ..) = biome_materials(w.planet.biome_at(w.seed, x, z));
        assert_eq!(w.voxel_at(x, h, z), top);
        assert_eq!(w.voxel_at(x, h - 4, z), Voxel::ROCK);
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

    fn world_of(kind: PlanetKind, seed: u64) -> WorldParams {
        let mut w = WorldParams::new(Seed(seed));
        w.planet.kind = kind;
        w
    }

    /// Top voxel of the first wild column of `biome`, if any.
    fn wild_top(w: &WorldParams, biome: Biome) -> Option<Voxel> {
        (-60..60)
            .flat_map(|i| (-60..60).map(move |j| (i * 23, j * 23)))
            .find(|&(x, z)| !w.in_city(x, z) && w.planet.biome_at(w.seed, x, z) == biome)
            .map(|(x, z)| w.voxel_at(x, w.wild_height(x, z), z))
    }

    #[test]
    fn biomes_have_their_own_ground() {
        let cases = [
            (PlanetKind::Desert, Biome::Desert, &[Voxel::SAND][..]),
            (
                PlanetKind::Frozen,
                Biome::Tundra,
                &[Voxel::SNOW, Voxel::ICE][..],
            ),
            (PlanetKind::Jungle, Biome::Jungle, &[Voxel::MOSS][..]),
            (
                PlanetKind::Volcanic,
                Biome::Volcanic,
                &[Voxel::BASALT, Voxel::LAVA][..],
            ),
        ];
        for (kind, biome, expected) in cases {
            let top = (1..6)
                .find_map(|s| wild_top(&world_of(kind, s), biome))
                .unwrap_or_else(|| panic!("no {biome:?} on {kind:?} planets"));
            assert!(expected.contains(&top), "{biome:?} ground is {top:?}");
        }
    }

    #[test]
    fn jungles_grow_trees() {
        let w = world_of(PlanetKind::Jungle, 2);
        // Dense scan: trees sit on a 7-voxel grid that a sparse sample would miss.
        let dense = (-300..300).flat_map(|x| (-40..40).map(move |z| (x, z * 5)));
        let tree = dense.into_iter().find(|&(x, z)| {
            let h = w.wild_height(x, z);
            !w.in_city(x, z) && w.voxel_at(x, h + 1, z) == Voxel::TRUNK
        });
        let (x, z) = tree.expect("a tree trunk");
        let top = w.surface_at(x, z);
        assert_eq!(w.voxel_at(x, top, z), Voxel::LEAF, "canopy over the trunk");
    }

    #[test]
    fn city_edges_are_walkable() {
        for seed in 1..=6 {
            let w = WorldParams::new(Seed(seed));
            let ground = w.terrain.base_height.floor() as i32;
            for (x, z) in columns() {
                if w.in_city(x, z) && !w.in_city(x + 1, z) {
                    let step = (w.wild_height(x + 1, z) - ground).abs();
                    assert!(step <= 1, "seed {seed} cliff of {step} at ({x},{z})");
                }
            }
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
