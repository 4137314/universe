//! What voxels are made of, and what it takes to dig them.
//!
//! Every material is a real one, with its real bulk density, Mohs hardness
//! and unconfined compressive strength (UCS). Mechanical excavation needs a
//! specific energy (MJ/m³) of the same order as the rock's UCS in `MPa`, so
//! digging time is that energy over the tool's power. Loose materials still
//! need energy to move: [`HANDLING`] sets the floor.
//!
//! Two declared game compressions keep the numbers playable:
//! - [`TIME_COMPRESSION`]: a minute of real digging passes in a fraction of a
//!   second (a 1 m³ voxel of granite would otherwise take a pickaxe days);
//! - [`SAMPLE`]: you keep the beneficiated fraction of a voxel, not the whole
//!   tonne-plus of it; the rest is tailings.

use crate::voxel::Voxel;

/// Real seconds of excavation per game second.
pub const TIME_COMPRESSION: f32 = 200_000.0;
/// Fraction of a dug voxel's mass that is kept as resources.
pub const SAMPLE: f32 = 0.01;
/// Minimum excavation energy of any material (moving it), MJ/m³.
pub const HANDLING: f32 = 10.0;

/// A refined resource, counted in kilograms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Resource {
    Iron,
    Silicon,
    Aluminium,
    Magnesium,
    Calcium,
    Copper,
    Carbon,
    Water,
    Neon,
}

impl Resource {
    pub const ALL: [Resource; 9] = [
        Resource::Iron,
        Resource::Silicon,
        Resource::Aluminium,
        Resource::Magnesium,
        Resource::Calcium,
        Resource::Copper,
        Resource::Carbon,
        Resource::Water,
        Resource::Neon,
    ];

    /// Chemical symbol or formula.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Resource::Iron => "Fe",
            Resource::Silicon => "Si",
            Resource::Aluminium => "Al",
            Resource::Magnesium => "Mg",
            Resource::Calcium => "Ca",
            Resource::Copper => "Cu",
            Resource::Carbon => "C",
            Resource::Water => "H2O",
            Resource::Neon => "Ne",
        }
    }

    /// Parses [`Resource::name`].
    #[must_use]
    pub fn parse(name: &str) -> Option<Resource> {
        Resource::ALL.into_iter().find(|r| r.name() == name)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Resource::Iron => "iron",
            Resource::Silicon => "silicon",
            Resource::Aluminium => "aluminium",
            Resource::Magnesium => "magnesium",
            Resource::Calcium => "calcium",
            Resource::Copper => "copper",
            Resource::Carbon => "carbon",
            Resource::Water => "water",
            Resource::Neon => "neon",
        }
    }
}

/// Physical properties of a voxel material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// What it really is.
    pub name: &'static str,
    /// Bulk density, kg/m³.
    pub density: f32,
    /// Mohs scratch hardness (decides which tools can cut it).
    pub mohs: f32,
    /// Unconfined compressive strength, `MPa` (decides digging energy).
    pub ucs: f32,
    /// Mass fraction of each resource in the material.
    pub composition: &'static [(Resource, f32)],
}

use Resource::{Aluminium, Calcium, Carbon, Copper, Iron, Magnesium, Neon, Silicon, Water};

/// Shorthand constructor for the tables below.
#[allow(
    clippy::unnecessary_wraps,
    reason = "every table arm returns an Option"
)]
const fn m(
    name: &'static str,
    density: f32,
    mohs: f32,
    ucs: f32,
    composition: &'static [(Resource, f32)],
) -> Option<Material> {
    Some(Material {
        name,
        density,
        mohs,
        ucs,
        composition,
    })
}

/// The material a voxel is made of; `None` for air and molten lava.
#[must_use]
pub fn material(voxel: Voxel) -> Option<Material> {
    natural(voxel).or_else(|| built(voxel))
}

/// Rocks, ices, soils and plants. Compositions are typical elemental mass
/// fractions (granite ~72% `SiO2`, basalt ~49% `SiO2` and ~11% `FeO`, wood ~50%
/// carbon of dry mass, ...).
fn natural(voxel: Voxel) -> Option<Material> {
    match voxel {
        Voxel::ROCK => m(
            "granite",
            2_700.0,
            6.0,
            200.0,
            &[
                (Silicon, 0.32),
                (Aluminium, 0.08),
                (Iron, 0.03),
                (Calcium, 0.01),
            ],
        ),
        Voxel::BASALT => m(
            "basalt",
            2_900.0,
            6.0,
            250.0,
            &[
                (Silicon, 0.23),
                (Iron, 0.09),
                (Aluminium, 0.08),
                (Calcium, 0.07),
                (Magnesium, 0.04),
            ],
        ),
        Voxel::SOIL => m(
            "regolith",
            1_500.0,
            2.0,
            0.05,
            &[
                (Silicon, 0.28),
                (Iron, 0.04),
                (Aluminium, 0.05),
                (Carbon, 0.02),
                (Water, 0.1),
            ],
        ),
        Voxel::SURFACE => m(
            "topsoil",
            1_300.0,
            2.0,
            0.03,
            &[(Silicon, 0.25), (Carbon, 0.05), (Iron, 0.03), (Water, 0.2)],
        ),
        Voxel::SAND => m("quartz sand", 1_600.0, 7.0, 0.0, &[(Silicon, 0.46)]),
        Voxel::CRYSTAL => m("quartz crystal", 2_650.0, 7.0, 1_100.0, &[(Silicon, 0.467)]),
        Voxel::SNOW => m("snow", 300.0, 1.5, 0.1, &[(Water, 1.0)]),
        Voxel::ICE => m("water ice", 917.0, 1.5, 5.0, &[(Water, 1.0)]),
        Voxel::MOSS => m("moss mat", 400.0, 1.0, 0.0, &[(Carbon, 0.2), (Water, 0.6)]),
        Voxel::LEAF => m(
            "leaf litter",
            150.0,
            1.0,
            0.0,
            &[(Carbon, 0.2), (Water, 0.6)],
        ),
        Voxel::TRUNK => m("wood", 600.0, 2.0, 40.0, &[(Carbon, 0.5), (Water, 0.15)]),
        _ => None,
    }
}

/// Manufactured materials and the player's stations.
fn built(voxel: Voxel) -> Option<Material> {
    match voxel {
        Voxel::CONCRETE => m(
            "concrete",
            2_400.0,
            5.0,
            30.0,
            &[
                (Calcium, 0.15),
                (Silicon, 0.2),
                (Aluminium, 0.03),
                (Iron, 0.02),
            ],
        ),
        Voxel::ASPHALT => m(
            "asphalt",
            2_300.0,
            3.0,
            5.0,
            &[(Silicon, 0.3), (Carbon, 0.05), (Calcium, 0.04)],
        ),
        Voxel::PANEL => m(
            "aluminium alloy",
            2_700.0,
            3.0,
            300.0,
            &[(Aluminium, 0.93), (Copper, 0.04), (Magnesium, 0.015)],
        ),
        Voxel::GLASS => m(
            "soda-lime glass",
            2_500.0,
            5.5,
            1_000.0,
            &[(Silicon, 0.33), (Calcium, 0.07)],
        ),
        // Mostly hollow tubes: glass with a trace of neon fill gas.
        Voxel::NEON => m(
            "neon tube",
            120.0,
            5.5,
            50.0,
            &[(Silicon, 0.3), (Neon, 0.01), (Copper, 0.05)],
        ),
        // Stations: what they are built from.
        Voxel::WORKBENCH => m(
            "timber workbench",
            600.0,
            2.0,
            40.0,
            &[(Carbon, 0.45), (Iron, 0.05)],
        ),
        Voxel::FURNACE => m(
            "fire-brick furnace",
            1_900.0,
            5.0,
            20.0,
            &[(Silicon, 0.3), (Aluminium, 0.1), (Calcium, 0.05)],
        ),
        Voxel::FABRICATOR => m(
            "CNC fabricator",
            3_000.0,
            4.5,
            250.0,
            &[
                (Iron, 0.6),
                (Aluminium, 0.2),
                (Copper, 0.05),
                (Silicon, 0.02),
            ],
        ),
        // Artefacts: light enough to pick up by hand.
        Voxel::BOOK => m("paper", 700.0, 2.0, 0.5, &[(Carbon, 0.45)]),
        Voxel::DRIVE => m(
            "data drive",
            1_500.0,
            3.0,
            0.5,
            &[(Aluminium, 0.5), (Silicon, 0.1), (Copper, 0.05)],
        ),
        Voxel::DEVICE => m(
            "machine parts",
            2_000.0,
            4.0,
            0.5,
            &[(Iron, 0.4), (Copper, 0.15), (Aluminium, 0.2)],
        ),
        Voxel::TERMINAL => m(
            "terminal",
            1_800.0,
            5.0,
            0.5,
            &[(Aluminium, 0.35), (Silicon, 0.25), (Copper, 0.05)],
        ),
        _ => None,
    }
}

/// Something that digs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tool {
    Hands,
    Shovel,
    Pickaxe,
    /// Electric rotary hammer drill.
    Drill,
    /// Handheld plasma cutter that vaporises and collects material.
    Manipulator,
}

impl Tool {
    pub const ALL: [Tool; 5] = [
        Tool::Hands,
        Tool::Shovel,
        Tool::Pickaxe,
        Tool::Drill,
        Tool::Manipulator,
    ];

    /// Mechanical power delivered to the material, W.
    #[must_use]
    pub fn power(self) -> f32 {
        match self {
            // A person working hard sustains ~100 W; hands waste most of it.
            Tool::Hands => 60.0,
            Tool::Shovel => 150.0,
            Tool::Pickaxe => 250.0,
            Tool::Drill => 800.0,
            Tool::Manipulator => 2_500.0,
        }
    }

    /// Hardest material it can cut (Mohs).
    #[must_use]
    pub fn max_mohs(self) -> f32 {
        match self {
            Tool::Hands => 2.0,
            // Hardened steel edges (~Mohs 6.5) and tungsten carbide (~9).
            Tool::Shovel => 2.5,
            Tool::Pickaxe => 6.5,
            Tool::Drill => 9.0,
            // Thermal cutting does not care about hardness.
            Tool::Manipulator => 10.0,
        }
    }

    /// Tools that work only on loose material (no strength to speak of).
    #[must_use]
    pub fn loose_only(self) -> bool {
        matches!(self, Tool::Hands | Tool::Shovel)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Tool::Hands => "hands",
            Tool::Shovel => "shovel",
            Tool::Pickaxe => "pickaxe",
            Tool::Drill => "hammer drill",
            Tool::Manipulator => "plasma manipulator",
        }
    }
}

/// Strength below which a material counts as loose, `MPa`.
pub const LOOSE: f32 = 1.0;

/// Excavation energy of a material, MJ per m³.
#[must_use]
pub fn dig_energy(m: &Material) -> f32 {
    m.ucs.max(HANDLING)
}

/// Game seconds for `tool` to dig one voxel, or `None` if it cannot.
#[must_use]
pub fn dig_time(tool: Tool, voxel: Voxel) -> Option<f32> {
    let m = material(voxel)?;
    // Loose grains are scooped, not cut: their hardness does not matter.
    let loose = m.ucs < LOOSE;
    if !loose && (tool.loose_only() || m.mohs > tool.max_mohs()) {
        return None;
    }
    Some(dig_energy(&m) * 1e6 / tool.power() / TIME_COMPRESSION)
}

/// Resources (kg) recovered from digging one voxel.
#[must_use]
pub fn yields(voxel: Voxel) -> Vec<(Resource, f32)> {
    material(voxel).map_or_else(Vec::new, |m| {
        m.composition
            .iter()
            .map(|&(r, f)| (r, m.density * f * SAMPLE))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOLIDS: [Voxel; 16] = [
        Voxel::ROCK,
        Voxel::SOIL,
        Voxel::SURFACE,
        Voxel::CRYSTAL,
        Voxel::CONCRETE,
        Voxel::PANEL,
        Voxel::GLASS,
        Voxel::NEON,
        Voxel::ASPHALT,
        Voxel::SAND,
        Voxel::SNOW,
        Voxel::ICE,
        Voxel::BASALT,
        Voxel::MOSS,
        Voxel::TRUNK,
        Voxel::LEAF,
    ];

    #[test]
    fn every_solid_is_a_real_material() {
        for v in SOLIDS {
            let m = material(v).unwrap_or_else(|| panic!("{v:?} has no material"));
            assert!((100.0..=8_000.0).contains(&m.density), "{}", m.name);
            assert!((0.0..=10.0).contains(&m.mohs), "{}", m.name);
            let total: f32 = m.composition.iter().map(|(_, f)| f).sum();
            assert!(
                total <= 1.0 + 1e-6,
                "{} composition sums to {total}",
                m.name
            );
        }
        assert!(material(Voxel::AIR).is_none());
        assert!(material(Voxel::LAVA).is_none());
        // Spot checks against handbook values.
        assert!((material(Voxel::ICE).unwrap().density - 917.0).abs() < 1.0);
        assert!((2_600.0..2_800.0).contains(&material(Voxel::ROCK).unwrap().density));
    }

    #[test]
    fn tools_respect_hardness() {
        assert_eq!(
            dig_time(Tool::Hands, Voxel::ROCK),
            None,
            "no bare-handed granite"
        );
        assert_eq!(dig_time(Tool::Shovel, Voxel::ICE), None, "ice is not loose");
        assert!(
            dig_time(Tool::Hands, Voxel::SAND).is_some(),
            "sand is loose"
        );
        assert!(dig_time(Tool::Shovel, Voxel::SOIL).is_some());
        assert!(dig_time(Tool::Pickaxe, Voxel::ROCK).is_some());
        assert_eq!(
            dig_time(Tool::Pickaxe, Voxel::CRYSTAL),
            None,
            "quartz is Mohs 7"
        );
        assert!(dig_time(Tool::Drill, Voxel::CRYSTAL).is_some());
        for t in Tool::ALL {
            assert_eq!(dig_time(t, Voxel::LAVA), None);
            assert_eq!(dig_time(t, Voxel::AIR), None);
        }
    }

    #[test]
    fn digging_time_follows_energy_over_power() {
        let pick = dig_time(Tool::Pickaxe, Voxel::ROCK).unwrap();
        // 200 MJ at 250 W, compressed.
        let expected = 200e6 / 250.0 / TIME_COMPRESSION;
        assert!((pick - expected).abs() < 1e-3, "{pick} vs {expected}");
        assert!(
            (2.0..8.0).contains(&pick),
            "a pickaxe takes seconds on granite: {pick}"
        );
        let drill = dig_time(Tool::Drill, Voxel::ROCK).unwrap();
        let plasma = dig_time(Tool::Manipulator, Voxel::ROCK).unwrap();
        assert!(plasma < drill && drill < pick);
        // Basalt is stronger than granite.
        assert!(dig_time(Tool::Pickaxe, Voxel::BASALT).unwrap() > pick);
        // Loose material is quick but never instant.
        let sand = dig_time(Tool::Hands, Voxel::SAND).unwrap();
        assert!((0.2..2.0).contains(&sand), "{sand}");
        assert!(dig_time(Tool::Shovel, Voxel::SAND).unwrap() < sand);
    }

    #[test]
    fn yields_follow_composition() {
        let ice = yields(Voxel::ICE);
        assert_eq!(ice.len(), 1);
        assert_eq!(ice[0].0, Resource::Water);
        assert!((ice[0].1 - 917.0 * SAMPLE).abs() < 1e-3);
        let alloy = yields(Voxel::PANEL);
        let al = alloy
            .iter()
            .find(|(r, _)| *r == Resource::Aluminium)
            .unwrap()
            .1;
        assert!(
            alloy.iter().all(|&(_, kg)| kg <= al),
            "alloy is mostly aluminium"
        );
        for v in SOLIDS {
            let kg: f32 = yields(v).iter().map(|(_, kg)| kg).sum();
            assert!(kg <= material(v).unwrap().density * SAMPLE + 1e-3);
        }
        assert!(yields(Voxel::LAVA).is_empty());
    }
}
