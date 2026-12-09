//! The ship the survivor crashed in: six components, each working, damaged
//! or destroyed, and what it takes to repair them.

use serde::{Deserialize, Serialize};
use universe_core::Seed;

use crate::craft::Station;
use crate::matter::Resource;

/// A ship component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Hull,
    Reactor,
    Nozzle,
    Tank,
    Avionics,
    LifeSupport,
}

/// The state of a component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    Ok,
    Damaged,
    Destroyed,
}

impl Part {
    pub const ALL: [Part; 6] = [
        Part::Hull,
        Part::Reactor,
        Part::Nozzle,
        Part::Tank,
        Part::Avionics,
        Part::LifeSupport,
    ];

    /// Stable id, as in `repair:<id>`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Part::Hull => "hull",
            Part::Reactor => "reactor",
            Part::Nozzle => "nozzle",
            Part::Tank => "tank",
            Part::Avionics => "avionics",
            Part::LifeSupport => "life_support",
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Part::Hull => "hull",
            Part::Reactor => "reactor",
            Part::Nozzle => "nozzle",
            Part::Tank => "propellant tank",
            Part::Avionics => "avionics",
            Part::LifeSupport => "life support",
        }
    }
}

/// The crashed ship: one condition per [`Part::ALL`] entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wreck {
    pub parts: [Condition; 6],
}

impl Wreck {
    /// What the crash broke: never nothing, never everything.
    #[must_use]
    pub fn generate(seed: Seed) -> Wreck {
        let mut rng = seed.derive("wreck").rng();
        let mut parts = [Condition::Ok; 6];
        for p in &mut parts {
            *p = match rng.next_f32() {
                k if k < 0.25 => Condition::Ok,
                k if k < 0.75 => Condition::Damaged,
                _ => Condition::Destroyed,
            };
        }
        if parts.iter().all(|&c| c == Condition::Ok) {
            parts[1] = Condition::Damaged;
        }
        if !parts.contains(&Condition::Ok) {
            parts[0] = Condition::Ok;
        }
        Wreck { parts }
    }

    /// Every component works: it can fly.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.parts.iter().all(|&c| c == Condition::Ok)
    }
}

/// What a repair costs and where it is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Repair {
    /// `repair:<part>`, unlocked by knowledge.
    pub id: String,
    pub station: Station,
    /// Kilograms of each resource.
    pub inputs: Vec<(Resource, f32)>,
}

/// Fixing a component: a damaged one is patched at a workbench; a destroyed
/// one is rebuilt at a fabricator from twice the material.
#[must_use]
pub fn repair(part: Part, condition: Condition) -> Option<Repair> {
    use Resource::{Aluminium, Carbon, Copper, Iron, Silicon, Water};
    let base: &[(Resource, f32)] = match part {
        // Aluminium skin patches riveted over steel frames.
        Part::Hull => &[(Aluminium, 6.0), (Iron, 1.0)],
        // Welded aluminium tank with copper lines.
        Part::Tank => &[(Aluminium, 4.0), (Copper, 0.2)],
        // Steel pressure vessel, copper pump motors, control electronics.
        Part::Reactor => &[(Iron, 3.0), (Copper, 1.5), (Silicon, 0.5)],
        // Steel bell with copper cooling channels; carbon for the steel.
        Part::Nozzle => &[(Iron, 4.0), (Copper, 0.5), (Carbon, 0.2)],
        // Boards, wiring, housings.
        Part::Avionics => &[(Silicon, 0.4), (Copper, 0.3), (Aluminium, 0.3)],
        // Algae bioreactor: carbon, glass tubes, frame and its water.
        Part::LifeSupport => &[
            (Carbon, 2.0),
            (Silicon, 0.5),
            (Aluminium, 1.0),
            (Water, 5.0),
        ],
    };
    let (station, k) = match condition {
        Condition::Ok => return None,
        Condition::Damaged => (Station::Workbench, 1.0),
        Condition::Destroyed => (Station::Fabricator, 2.0),
    };
    Some(Repair {
        id: format!("repair:{}", part.id()),
        station,
        inputs: base.iter().map(|&(r, kg)| (r, kg * k)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Cargo;
    use crate::knowledge::{Graph, Mind};

    #[test]
    fn wrecks_are_never_whole_nor_scrap() {
        for s in 0..256 {
            let w = Wreck::generate(Seed(s));
            assert!(!w.whole(), "seed {s}");
            assert!(w.parts.contains(&Condition::Ok), "seed {s} is scrap");
        }
    }

    #[test]
    fn wrecks_are_seeded() {
        assert_eq!(Wreck::generate(Seed(3)), Wreck::generate(Seed(3)));
        let kinds: std::collections::BTreeSet<String> = (0..32)
            .map(|s| format!("{:?}", Wreck::generate(Seed(s)).parts))
            .collect();
        assert!(kinds.len() > 8);
    }

    #[test]
    fn destroyed_costs_double_at_the_fabricator() {
        let d = repair(Part::Reactor, Condition::Damaged).unwrap();
        let x = repair(Part::Reactor, Condition::Destroyed).unwrap();
        assert_eq!(d.id, "repair:reactor");
        assert_eq!(d.station, Station::Workbench);
        assert_eq!(x.station, Station::Fabricator);
        for (a, b) in d.inputs.iter().zip(&x.inputs) {
            assert_eq!(a.0, b.0);
            assert!((b.1 - 2.0 * a.1).abs() < 1e-6);
        }
    }

    #[test]
    fn ok_parts_need_no_repair() {
        for p in Part::ALL {
            assert!(repair(p, Condition::Ok).is_none());
        }
    }

    #[test]
    fn every_repair_is_unlocked() {
        let g = Graph::embedded();
        for p in Part::ALL {
            let id = repair(p, Condition::Damaged).unwrap().id;
            assert!(
                g.nodes().iter().any(|n| n.unlocks.repairs.contains(&id)),
                "no node unlocks {id}"
            );
        }
        for n in g.nodes() {
            for r in &n.unlocks.repairs {
                assert!(
                    Part::ALL
                        .iter()
                        .any(|&p| format!("repair:{}", p.id()) == *r),
                    "{} unlocks unknown {r}",
                    n.id
                );
            }
        }
    }

    #[test]
    fn repairs_need_their_knowledge() {
        let g = Graph::embedded();
        let mut m = Mind::starting(g, Seed(1));
        assert!(!m.can_repair(g, "repair:avionics"));
        m.known.insert("computing".into());
        assert!(m.can_repair(g, "repair:avionics"));
        assert!(Mind::legacy().can_repair(g, "repair:hull"));
    }

    #[test]
    fn paying_spends_and_checks_stations() {
        let mut cargo = Cargo::default();
        cargo.store(Resource::Iron, 5.0);
        let inputs = [(Resource::Iron, 4.0)];
        assert!(
            cargo
                .pay(Station::Workbench, &inputs, &[Station::Hand])
                .is_err()
        );
        assert!(
            cargo
                .pay(
                    Station::Workbench,
                    &inputs,
                    &[Station::Hand, Station::Workbench]
                )
                .is_ok()
        );
        assert!((cargo.kg(Resource::Iron) - 1.0).abs() < 1e-4);
        assert!(
            cargo
                .pay(Station::Workbench, &inputs, &[Station::Workbench])
                .is_err(),
            "only 1 kg left"
        );
    }
}
