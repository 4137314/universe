//! Planets and biomes.
//!
//! Every seed is a planet of one [`PlanetKind`]. Its kind biases two smooth
//! climate fields (temperature and moisture), and each column's [`Biome`] is
//! read from them, so a desert world still has the odd oasis and a frozen
//! world a few warm valleys. Biomes only pick materials and flora: terrain
//! height stays continuous, so biome borders never become cliffs.

use crate::noise::Fbm;
use universe_core::Seed;

/// The overall character of a planet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PlanetKind {
    Temperate,
    Desert,
    Frozen,
    Volcanic,
    Jungle,
    Crystalline,
}

impl PlanetKind {
    /// Surface air density, kg/m³ (Earth sea level is 1.225).
    #[must_use]
    pub fn air_density(self) -> f32 {
        match self {
            PlanetKind::Temperate => 1.225,
            // A deeper atmosphere than Earth's, as dense forests suggest.
            PlanetKind::Jungle => 1.4,
            PlanetKind::Desert => 0.9,
            // Cold air is dense.
            PlanetKind::Frozen => 1.5,
            // Thick CO2/SO2 envelope from outgassing.
            PlanetKind::Volcanic => 3.0,
            // A thin, Mars-like shell (Mars is ~0.02; this is a mid-way world).
            PlanetKind::Crystalline => 0.4,
        }
    }
}

impl PlanetKind {
    pub const ALL: [PlanetKind; 6] = [
        PlanetKind::Temperate,
        PlanetKind::Desert,
        PlanetKind::Frozen,
        PlanetKind::Volcanic,
        PlanetKind::Jungle,
        PlanetKind::Crystalline,
    ];

    /// Shifts applied to the (temperature, moisture) fields.
    fn climate_bias(self) -> (f32, f32) {
        match self {
            PlanetKind::Temperate | PlanetKind::Crystalline => (0.0, 0.0),
            PlanetKind::Desert => (0.2, -0.3),
            PlanetKind::Frozen => (-0.4, 0.05),
            PlanetKind::Volcanic => (0.4, -0.25),
            PlanetKind::Jungle => (0.1, 0.3),
        }
    }
}

/// A column's ecosystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Biome {
    Plains,
    Desert,
    Tundra,
    Glacier,
    Jungle,
    Volcanic,
    CrystalField,
}

/// Planet-wide parameters that are not geometry.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Planet {
    pub kind: PlanetKind,
    /// Gravity in voxels/s²; low enough that a jump always clears one voxel.
    pub gravity: f32,
}

/// Climate fields vary over about a kilometre.
const CLIMATE_FREQUENCY: f32 = 1.0 / 640.0;
const CRYSTAL_FREQUENCY: f32 = 1.0 / 200.0;

impl Planet {
    #[must_use]
    pub fn for_seed(seed: Seed) -> Self {
        let mut rng = seed.derive("planet").rng();
        let kind = PlanetKind::ALL[(rng.next_u64() % PlanetKind::ALL.len() as u64) as usize];
        Self {
            kind,
            gravity: rng.range_f32(14.0, 28.0),
        }
    }

    /// The biome of world column `(x, z)`.
    #[must_use]
    pub fn biome_at(&self, seed: Seed, x: i32, z: i32) -> Biome {
        let field = |label: &str, frequency: f32| {
            Fbm {
                octaves: 3,
                frequency,
                lacunarity: 2.0,
                gain: 0.5,
            }
            .sample(seed.derive(label), x as f32, z as f32)
        };
        let crystal_threshold = if self.kind == PlanetKind::Crystalline {
            0.5
        } else {
            0.8
        };
        if field("crystal-fields", CRYSTAL_FREQUENCY) > crystal_threshold {
            return Biome::CrystalField;
        }
        let (tb, mb) = self.kind.climate_bias();
        let t = field("temperature", CLIMATE_FREQUENCY) + tb;
        let m = field("moisture", CLIMATE_FREQUENCY * 1.3) + mb;
        match (t, m) {
            (t, m) if t < 0.3 && m > 0.55 => Biome::Glacier,
            (t, _) if t < 0.3 => Biome::Tundra,
            (t, m) if t > 0.75 && m < 0.4 => Biome::Volcanic,
            (_, m) if m < 0.35 => Biome::Desert,
            (_, m) if m > 0.62 => Biome::Jungle,
            _ => Biome::Plains,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn biomes(planet: Planet, seed: Seed) -> HashSet<Biome> {
        (-30..30)
            .flat_map(|i| (-30..30).map(move |j| (i * 64, j * 64)))
            .map(|(x, z)| planet.biome_at(seed, x, z))
            .collect()
    }

    #[test]
    fn seeds_give_every_planet_kind() {
        let kinds: HashSet<_> = (0..200).map(|s| Planet::for_seed(Seed(s)).kind).collect();
        assert_eq!(kinds.len(), PlanetKind::ALL.len());
    }

    #[test]
    fn gravity_keeps_one_voxel_jumps() {
        for s in 0..200 {
            let g = Planet::for_seed(Seed(s)).gravity;
            // Jump speed 8 voxels/s: apex 64 / (2g) must clear a voxel.
            assert!(64.0 / (2.0 * g) > 1.1, "seed {s} gravity {g}");
        }
    }

    #[test]
    fn a_planet_has_several_biomes() {
        for s in 0..20 {
            let p = Planet::for_seed(Seed(s));
            assert!(biomes(p, Seed(s)).len() >= 2, "seed {s} {:?}", p.kind);
        }
    }

    #[test]
    fn kind_shapes_the_climate() {
        let seed = Seed(3);
        let frozen = Planet {
            kind: PlanetKind::Frozen,
            gravity: 20.0,
        };
        let volcanic = Planet {
            kind: PlanetKind::Volcanic,
            ..frozen
        };
        let cold = biomes(frozen, seed);
        assert!(cold.contains(&Biome::Tundra) || cold.contains(&Biome::Glacier));
        assert!(!cold.contains(&Biome::Volcanic));
        assert!(biomes(volcanic, seed).contains(&Biome::Volcanic));
    }

    #[test]
    fn biomes_are_deterministic() {
        let p = Planet::for_seed(Seed(8));
        assert_eq!(
            p.biome_at(Seed(8), 123, -456),
            p.biome_at(Seed(8), 123, -456)
        );
    }

    #[test]
    fn air_density_is_physical() {
        for k in PlanetKind::ALL {
            assert!((0.05..=10.0).contains(&k.air_density()), "{k:?}");
        }
        assert!((PlanetKind::Temperate.air_density() - 1.225).abs() < 0.1);
        assert!(PlanetKind::Volcanic.air_density() > PlanetKind::Temperate.air_density());
        assert!(PlanetKind::Crystalline.air_density() < PlanetKind::Temperate.air_density());
    }
}
