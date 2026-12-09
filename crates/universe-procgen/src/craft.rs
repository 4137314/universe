//! Crafting: stations, items, recipes and the player's cargo.
//!
//! Recipes are bills of materials in kilograms of refined resources, built at
//! a station that can do the process: a workbench (cutting, fitting), a
//! furnace (smelting iron with carbon into steel, firing glass and cement) or
//! a fabricator (machining, electronics). Building a block costs the same
//! sampled fraction of its real composition that digging one yields (see
//! [`crate::matter::SAMPLE`]), so digging and building stay symmetric.

use std::collections::BTreeMap;

use crate::ballistics::Arm;
use crate::matter::{Resource, Tool, yields};
use crate::voxel::Voxel;

/// Where a recipe can be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Station {
    /// Anywhere, by hand.
    Hand,
    Workbench,
    Furnace,
    Fabricator,
}

impl Station {
    /// The block that provides it in the world, if any.
    #[must_use]
    pub fn block(self) -> Option<Voxel> {
        match self {
            Station::Hand => None,
            Station::Workbench => Some(Voxel::WORKBENCH),
            Station::Furnace => Some(Voxel::FURNACE),
            Station::Fabricator => Some(Voxel::FABRICATOR),
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Station::Hand => "hand",
            Station::Workbench => "workbench",
            Station::Furnace => "furnace",
            Station::Fabricator => "fabricator",
        }
    }
}

/// Something carried that is not a raw resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Tool(Tool),
    /// A placeable block (stations are blocks too).
    Block(Voxel),
    Weapon(Arm),
    /// Cartridges for chemical guns.
    Ammo,
    /// Dried algae ration.
    Ration,
    /// Flask of filtered water.
    Flask,
    /// Worn equipment that drives the HUD.
    Gear(Gear),
}

/// Worn equipment (see [`crate::hud`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Gear {
    HelmetMk1,
    HelmetMk2,
    WristComputer,
}

impl Gear {
    pub const ALL: [Gear; 3] = [Gear::HelmetMk1, Gear::HelmetMk2, Gear::WristComputer];

    /// Stable id, the part after `gear:`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Gear::HelmetMk1 => "helmet_mk1",
            Gear::HelmetMk2 => "helmet_mk2",
            Gear::WristComputer => "wrist_computer",
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Gear::HelmetMk1 => "Mk1 helmet",
            Gear::HelmetMk2 => "Mk2 helmet",
            Gear::WristComputer => "wrist computer",
        }
    }
}

impl Item {
    /// Stable text id for save files: `tool:pickaxe`, `block:19`.
    #[must_use]
    pub fn id(self) -> String {
        match self {
            Item::Tool(t) => format!("tool:{}", t.name().replace(' ', "_")),
            Item::Block(v) => format!("block:{}", v.0),
            Item::Weapon(a) => format!("weapon:{}", a.id()),
            Item::Ammo => "ammo".to_owned(),
            Item::Ration => "ration".to_owned(),
            Item::Flask => "flask".to_owned(),
            Item::Gear(g) => format!("gear:{}", g.id()),
        }
    }

    /// Parses [`Item::id`]; `None` for anything unknown.
    #[must_use]
    pub fn parse(id: &str) -> Option<Item> {
        match id {
            "ammo" => return Some(Item::Ammo),
            "ration" => return Some(Item::Ration),
            "flask" => return Some(Item::Flask),
            _ => {}
        }
        if let Some(name) = id.strip_prefix("gear:") {
            return Gear::ALL
                .into_iter()
                .find(|g| g.id() == name)
                .map(Item::Gear);
        }
        if let Some(name) = id.strip_prefix("weapon:") {
            return Arm::ALL
                .into_iter()
                .find(|a| a.id() == name)
                .map(Item::Weapon);
        }
        if let Some(name) = id.strip_prefix("tool:") {
            return Tool::ALL
                .into_iter()
                .find(|t| t.name().replace(' ', "_") == name)
                .map(Item::Tool);
        }
        let v: u8 = id.strip_prefix("block:")?.parse().ok()?;
        (crate::matter::material(Voxel(v)).is_some()).then_some(Item::Block(Voxel(v)))
    }

    #[must_use]
    pub fn name(self) -> String {
        match self {
            Item::Tool(t) => t.name().to_owned(),
            Item::Weapon(a) => a.weapon().name.to_owned(),
            Item::Ammo => "cartridges".to_owned(),
            Item::Ration => "algae ration".to_owned(),
            Item::Flask => "water flask".to_owned(),
            Item::Gear(g) => g.name().to_owned(),
            Item::Block(v) => crate::matter::material(v)
                .map_or_else(|| format!("block {}", v.0), |m| m.name.to_owned()),
        }
    }
}

/// A bill of materials.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub output: Item,
    /// How many a batch makes.
    pub count: u32,
    pub station: Station,
    /// Kilograms of each resource consumed.
    pub inputs: Vec<(Resource, f32)>,
}

use Resource::{Aluminium, Carbon, Copper, Iron, Magnesium, Neon, Silicon};

/// Every recipe in the game.
#[must_use]
pub fn recipes() -> Vec<Recipe> {
    let r = |output, station, inputs: &[(Resource, f32)]| Recipe {
        output,
        count: 1,
        station,
        inputs: inputs.to_vec(),
    };
    let mut out = vec![
        // ~20 kg of timber (half of it carbon) with iron fittings.
        r(
            Item::Block(Voxel::WORKBENCH),
            Station::Hand,
            &[(Carbon, 10.0), (Iron, 1.0)],
        ),
        // A cob furnace: fired silicate bricks in clay mortar (alumino-silicates),
        // the way bloomeries were built before lime mortar.
        r(
            Item::Block(Voxel::FURNACE),
            Station::Workbench,
            &[(Silicon, 20.0), (Aluminium, 4.0), (Iron, 1.0)],
        ),
        // A small CNC mill with controller: steel frame, aluminium, copper windings, silicon chips.
        r(
            Item::Block(Voxel::FABRICATOR),
            Station::Furnace,
            &[
                (Iron, 15.0),
                (Aluminium, 5.0),
                (Copper, 1.5),
                (Silicon, 0.5),
                (Carbon, 0.2),
            ],
        ),
        // Steel blade (Fe + ~0.4% C) on a wooden handle.
        r(
            Item::Tool(Tool::Shovel),
            Station::Workbench,
            &[(Iron, 1.2), (Carbon, 0.4)],
        ),
        // Forged and quenched steel head: needs the furnace.
        r(
            Item::Tool(Tool::Pickaxe),
            Station::Furnace,
            &[(Iron, 2.5), (Carbon, 0.5)],
        ),
        // Motor (copper windings), gearbox, carbide bit, aluminium housing.
        r(
            Item::Tool(Tool::Drill),
            Station::Fabricator,
            &[(Iron, 1.5), (Aluminium, 1.0), (Copper, 0.6), (Silicon, 0.1)],
        ),
        // Plasma torch: copper electrode and nozzle, neon working gas, power electronics.
        r(
            Item::Tool(Tool::Manipulator),
            Station::Fabricator,
            &[
                (Aluminium, 2.0),
                (Copper, 1.0),
                (Silicon, 0.4),
                (Neon, 0.05),
                (Magnesium, 0.1),
                (Iron, 0.5),
            ],
        ),
    ];
    out.extend(arms());
    out.extend(gear());
    // Twenty copper-jacketed steel-core rounds with carbon-based propellant.
    out.push(Recipe {
        output: Item::Ammo,
        count: 20,
        station: Station::Furnace,
        inputs: vec![(Copper, 0.1), (Iron, 0.12), (Carbon, 0.02)],
    });
    // Spirulina grown in a culture tank on the bench: ~150 g dry from
    // carbon (as CO2) and water; 600 kcal.
    out.push(Recipe {
        output: Item::Ration,
        count: 1,
        station: Station::Workbench,
        inputs: vec![(Carbon, 0.15), (Resource::Water, 0.6)],
    });
    // Half a litre through a cloth-and-charcoal filter.
    out.push(Recipe {
        output: Item::Flask,
        count: 1,
        station: Station::Hand,
        inputs: vec![(Resource::Water, 0.5), (Carbon, 0.01)],
    });
    // Building blocks cost what digging them yields.
    for (block, station) in [
        (Voxel::SAND, Station::Hand),
        (Voxel::SOIL, Station::Hand),
        (Voxel::SNOW, Station::Hand),
        (Voxel::TRUNK, Station::Workbench),
        (Voxel::CONCRETE, Station::Furnace),
        (Voxel::GLASS, Station::Furnace),
        (Voxel::PANEL, Station::Fabricator),
        (Voxel::NEON, Station::Fabricator),
    ] {
        out.push(Recipe {
            output: Item::Block(block),
            count: 1,
            station,
            inputs: yields(block),
        });
    }
    out
}

/// Worn electronics, all made at the fabricator.
fn gear() -> Vec<Recipe> {
    let r = |g, inputs: &[(Resource, f32)]| Recipe {
        output: Item::Gear(g),
        count: 1,
        station: Station::Fabricator,
        inputs: inputs.to_vec(),
    };
    vec![
        // Aluminium shell, glass visor, a small head-up display and its wiring.
        r(
            Gear::HelmetMk1,
            &[(Aluminium, 1.2), (Silicon, 0.4), (Copper, 0.05)],
        ),
        // As Mk1, plus a grating spectrometer with a neon calibration lamp.
        r(
            Gear::HelmetMk2,
            &[
                (Aluminium, 1.3),
                (Silicon, 0.6),
                (Copper, 0.1),
                (Neon, 0.01),
            ],
        ),
        // About 250 g: case, board, screen, a small iron-phosphate cell.
        r(
            Gear::WristComputer,
            &[
                (Aluminium, 0.15),
                (Silicon, 0.05),
                (Copper, 0.03),
                (Iron, 0.02),
            ],
        ),
    ]
}

/// Weapons: bills of materials of real designs.
fn arms() -> Vec<Recipe> {
    let r = |output, station, inputs: &[(Resource, f32)]| Recipe {
        output,
        count: 1,
        station,
        inputs: inputs.to_vec(),
    };
    vec![
        // Polymer (carbon) frame, steel slide and barrel, copper springs.
        r(
            Item::Weapon(Arm::Pistol),
            Station::Fabricator,
            &[(Iron, 0.6), (Carbon, 0.15), (Copper, 0.02)],
        ),
        // Steel barrel and bolt, aluminium receiver, polymer furniture.
        r(
            Item::Weapon(Arm::Rifle),
            Station::Fabricator,
            &[(Iron, 2.4), (Aluminium, 0.4), (Carbon, 0.3)],
        ),
        // Copper drive coils, steel barrel, aluminium body, silicon switching.
        r(
            Item::Weapon(Arm::Coilgun),
            Station::Fabricator,
            &[(Copper, 2.0), (Iron, 1.5), (Aluminium, 1.0), (Silicon, 0.3)],
        ),
        // Laser diodes and optics (silicon), neon gain medium, copper heat sinks.
        r(
            Item::Weapon(Arm::Laser),
            Station::Fabricator,
            &[
                (Aluminium, 1.2),
                (Copper, 0.8),
                (Silicon, 0.6),
                (Neon, 0.02),
                (Magnesium, 0.1),
            ],
        ),
    ]
}

/// Why something could not be crafted.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CraftError {
    #[error("needs a {}", .0.name())]
    Station(Station),
    #[error("needs {:.2} kg more {}", .1, .0.name())]
    Missing(Resource, f32),
}

/// What the player carries: resources by mass, items by count.
#[derive(Debug, Clone, PartialEq)]
pub struct Cargo {
    pub resources: BTreeMap<Resource, f32>,
    pub items: BTreeMap<Item, u32>,
    /// Most resource mass the suit can carry, kg.
    pub capacity: f32,
}

/// Exosuit cargo capacity, kg (a heavy hiking pack).
pub const SUIT_CAPACITY: f32 = 60.0;

impl Default for Cargo {
    fn default() -> Self {
        Self {
            resources: BTreeMap::new(),
            items: BTreeMap::new(),
            capacity: SUIT_CAPACITY,
        }
    }
}

impl Cargo {
    /// Total resource mass carried, kg.
    #[must_use]
    pub fn mass(&self) -> f32 {
        // A fold from +0.0: `sum` of nothing is -0.0, which prints as "-0.0".
        self.resources.values().fold(0.0, |a, b| a + b)
    }

    #[must_use]
    pub fn kg(&self, r: Resource) -> f32 {
        self.resources.get(&r).copied().unwrap_or(0.0)
    }

    #[must_use]
    pub fn count(&self, item: Item) -> u32 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    /// Stores up to `kg` of a resource; returns how much fit.
    pub fn store(&mut self, r: Resource, kg: f32) -> f32 {
        let fit = kg.clamp(0.0, (self.capacity - self.mass()).max(0.0));
        if fit > 0.0 {
            *self.resources.entry(r).or_default() += fit;
        }
        fit
    }

    /// Throws away everything carried of a resource; returns the kg dumped.
    pub fn dump(&mut self, r: Resource) -> f32 {
        self.resources.remove(&r).unwrap_or(0.0)
    }

    pub fn give(&mut self, item: Item, n: u32) {
        *self.items.entry(item).or_default() += n;
    }

    /// Removes one item; false if there was none.
    pub fn take(&mut self, item: Item) -> bool {
        match self.items.get_mut(&item) {
            Some(n) if *n > 0 => {
                *n -= 1;
                if *n == 0 {
                    self.items.remove(&item);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether `recipe` can be made with `stations` at hand.
    pub fn check(&self, recipe: &Recipe, stations: &[Station]) -> Result<(), CraftError> {
        self.affords(recipe.station, &recipe.inputs, stations)
    }

    /// Whether `inputs` are carried and `station` is at hand.
    ///
    /// # Errors
    /// The missing station or the first resource short.
    pub fn affords(
        &self,
        station: Station,
        inputs: &[(Resource, f32)],
        stations: &[Station],
    ) -> Result<(), CraftError> {
        if station != Station::Hand && !stations.contains(&station) {
            return Err(CraftError::Station(station));
        }
        for &(r, kg) in inputs {
            let short = kg - self.kg(r);
            if short > 1e-4 {
                return Err(CraftError::Missing(r, short));
            }
        }
        Ok(())
    }

    /// Makes `recipe`, consuming its inputs.
    pub fn craft(&mut self, recipe: &Recipe, stations: &[Station]) -> Result<(), CraftError> {
        self.pay(recipe.station, &recipe.inputs, stations)?;
        self.give(recipe.output, recipe.count);
        Ok(())
    }

    /// Spends `inputs` at `station` (a repair, or a recipe's bill).
    ///
    /// # Errors
    /// As [`Cargo::affords`]; nothing is spent then.
    pub fn pay(
        &mut self,
        station: Station,
        inputs: &[(Resource, f32)],
        stations: &[Station],
    ) -> Result<(), CraftError> {
        self.affords(station, inputs, stations)?;
        for &(r, kg) in inputs {
            let left = self.kg(r) - kg;
            if left > 1e-4 {
                self.resources.insert(r, left);
            } else {
                self.resources.remove(&r);
            }
        }
        Ok(())
    }

    /// The best digging tool carried.
    #[must_use]
    pub fn best_tool(&self) -> Tool {
        Tool::ALL
            .into_iter()
            .rev()
            .find(|&t| t == Tool::Hands || self.count(Item::Tool(t)) > 0)
            .unwrap_or(Tool::Hands)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn gear_ids_round_trip() {
        for g in Gear::ALL {
            let item = Item::Gear(g);
            assert_eq!(Item::parse(&item.id()), Some(item));
        }
        assert_eq!(Item::Gear(Gear::WristComputer).id(), "gear:wrist_computer");
    }

    use super::*;
    use crate::matter::dig_time;

    fn recipe(item: Item) -> Recipe {
        recipes().into_iter().find(|r| r.output == item).unwrap()
    }

    #[test]
    fn item_ids_round_trip() {
        for r in recipes() {
            assert_eq!(
                Item::parse(&r.output.id()),
                Some(r.output),
                "{}",
                r.output.id()
            );
        }
        assert_eq!(
            Item::parse("tool:plasma_manipulator"),
            Some(Item::Tool(Tool::Manipulator))
        );
        assert_eq!(Item::parse("block:14"), None, "lava is not an item");
        assert_eq!(Item::parse("block:999"), None);
        assert_eq!(Item::parse("sword"), None);
        assert_eq!(
            Item::parse("weapon:coilgun"),
            Some(Item::Weapon(Arm::Coilgun))
        );
        assert_eq!(Item::parse("ammo"), Some(Item::Ammo));
        for r in Resource::ALL {
            assert_eq!(Resource::parse(r.name()), Some(r));
        }
    }

    #[test]
    fn empty_cargo_weighs_plus_zero() {
        assert!(Cargo::default().mass().is_sign_positive());
    }

    #[test]
    fn cargo_is_limited_by_mass() {
        let mut c = Cargo::default();
        assert!((c.store(Resource::Iron, 40.0) - 40.0).abs() < 1e-6);
        assert!(
            (c.store(Resource::Water, 40.0) - 20.0).abs() < 1e-6,
            "only 20 kg left"
        );
        assert!((c.mass() - SUIT_CAPACITY).abs() < 1e-4);
        assert!(c.store(Resource::Water, 1.0).abs() < 1e-6);
    }

    #[test]
    fn dumping_frees_the_suit() {
        let mut c = Cargo::default();
        c.store(Resource::Silicon, 45.0);
        c.store(Resource::Water, 15.0);
        assert!((c.dump(Resource::Silicon) - 45.0).abs() < 1e-6);
        assert!((c.mass() - 15.0).abs() < 1e-4);
        assert!(c.kg(Resource::Silicon).abs() < f32::EPSILON);
        assert!(
            !c.resources.contains_key(&Resource::Silicon),
            "no 0 kg line left behind"
        );
        assert!(
            c.dump(Resource::Iron).abs() < f32::EPSILON,
            "nothing to dump"
        );
        assert!(
            (c.store(Resource::Carbon, 10.0) - 10.0).abs() < 1e-6,
            "room again"
        );
    }

    #[test]
    fn crafting_needs_the_station_and_the_inputs() {
        let pick = recipe(Item::Tool(Tool::Pickaxe));
        let mut c = Cargo::default();
        assert_eq!(
            c.check(&pick, &[Station::Hand]),
            Err(CraftError::Station(Station::Furnace))
        );
        let err = c
            .check(&pick, &[Station::Hand, Station::Furnace])
            .unwrap_err();
        assert!(matches!(err, CraftError::Missing(Resource::Iron, kg) if (kg - 2.5).abs() < 1e-4));
        c.store(Resource::Iron, 3.0);
        c.store(Resource::Carbon, 1.0);
        c.craft(&pick, &[Station::Hand, Station::Furnace]).unwrap();
        assert_eq!(c.count(Item::Tool(Tool::Pickaxe)), 1);
        assert!((c.kg(Resource::Iron) - 0.5).abs() < 1e-4);
        assert_eq!(c.best_tool(), Tool::Pickaxe);
    }

    #[test]
    fn a_failed_craft_changes_nothing() {
        let mut c = Cargo::default();
        c.store(Resource::Iron, 1.0);
        let before = c.clone();
        assert!(
            c.craft(&recipe(Item::Tool(Tool::Pickaxe)), &[Station::Furnace])
                .is_err()
        );
        assert_eq!(c, before);
    }

    /// From bare hands, every recipe is reachable: some voxel diggable with
    /// the tools you have yields each input, and each station gets built.
    #[test]
    fn everything_is_reachable_from_bare_hands() {
        let all = recipes();
        let natural = [
            Voxel::SAND,
            Voxel::SOIL,
            Voxel::SURFACE,
            Voxel::SNOW,
            Voxel::ICE,
            Voxel::MOSS,
            Voxel::LEAF,
            Voxel::TRUNK,
            Voxel::ROCK,
            Voxel::BASALT,
            Voxel::CRYSTAL,
            Voxel::CONCRETE,
            Voxel::ASPHALT,
            Voxel::PANEL,
            Voxel::GLASS,
            Voxel::NEON,
        ];
        let mut tools = vec![Tool::Hands];
        let mut stations = vec![Station::Hand];
        let mut made: Vec<Item> = Vec::new();
        loop {
            let obtainable: Vec<Resource> = natural
                .iter()
                .filter(|&&v| tools.iter().any(|&t| dig_time(t, v).is_some()))
                .flat_map(|&v| yields(v).into_iter().map(|(r, _)| r))
                .collect();
            let mut progressed = false;
            for r in &all {
                if made.contains(&r.output) || !stations.contains(&r.station) {
                    continue;
                }
                if r.inputs.iter().all(|(res, _)| obtainable.contains(res)) {
                    made.push(r.output);
                    progressed = true;
                    match r.output {
                        Item::Tool(t) => tools.push(t),
                        Item::Block(Voxel::WORKBENCH) => stations.push(Station::Workbench),
                        Item::Block(Voxel::FURNACE) => stations.push(Station::Furnace),
                        Item::Block(Voxel::FABRICATOR) => stations.push(Station::Fabricator),
                        Item::Block(_)
                        | Item::Weapon(_)
                        | Item::Ammo
                        | Item::Ration
                        | Item::Flask
                        | Item::Gear(_) => {}
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        let missing: Vec<_> = all
            .iter()
            .filter(|r| !made.contains(&r.output))
            .map(|r| r.output)
            .collect();
        assert!(missing.is_empty(), "unreachable: {missing:?}");
    }
}
