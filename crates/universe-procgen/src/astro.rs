//! Star systems and spaceflight.
//!
//! Every world belongs to a system of planets generated from its home seed.
//! Planets get a radius and a rocky density, so their real surface gravity
//! and escape velocity follow from Newton. Travel costs Δv: climbing out of
//! the departure planet's well, a Hohmann transfer around the star, and a
//! powered landing where there is no air to brake in. The Tsiolkovsky rocket
//! equation turns that into propellant.
//!
//! Ships are nuclear thermal rockets (NERVA was ground-tested in the 1960s):
//! a fission reactor heats hydrogen to ~2500 K for an exhaust of 8.8 km/s.
//! The hydrogen comes from water (11.2 % hydrogen by mass) split by the
//! reactor's power at rest. Masses use the same [`SAMPLE`] scale as mining.

use universe_core::Seed;

use crate::biome::{Planet, PlanetKind};
use crate::matter::{SAMPLE, TIME_COMPRESSION};

/// Newton's constant, m³ kg⁻¹ s⁻².
pub const G: f64 = 6.674e-11;
/// Standard gravitational parameter of a Sun-like star, m³ s⁻².
pub const MU_STAR: f64 = 1.327e20;
/// Astronomical unit, m.
pub const AU: f64 = 1.496e11;
/// Hydrogen mass fraction of water.
pub const H_IN_WATER: f64 = 2.016 / 18.015;

/// A planet of a system.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub name: String,
    pub seed: Seed,
    pub kind: PlanetKind,
    /// Radius, m.
    pub radius: f64,
    /// Mean density, kg/m³.
    pub density: f64,
    /// Orbit radius, m.
    pub orbit: f64,
}

impl Body {
    /// Surface gravity, m/s².
    #[must_use]
    pub fn gravity(&self) -> f64 {
        4.0 / 3.0 * std::f64::consts::PI * G * self.density * self.radius
    }

    /// Escape velocity from the surface, m/s.
    #[must_use]
    pub fn escape_velocity(&self) -> f64 {
        (2.0 * self.gravity() * self.radius).sqrt()
    }

    /// Whether the air is thick enough to aerobrake a landing.
    #[must_use]
    pub fn aerobrakes(&self) -> bool {
        // Mars (0.02 kg/m³) is enough for heat shields and parachutes.
        self.kind.air_density() >= 0.01 && self.kind != PlanetKind::Crystalline
    }
}

/// Planets in a system, the home world first.
pub const PLANETS: usize = 5;

/// The system a home seed belongs to; `bodies[0]` is the home world.
#[must_use]
pub fn system(home: Seed) -> Vec<Body> {
    // Titius-Bode-like slots, AU: well apart, all inside 6 AU.
    const SLOTS: [f64; PLANETS] = [0.7, 1.0, 1.6, 2.8, 5.2];
    let mut rng = home.derive("system").rng();
    let home_slot = (rng.next_u64() % PLANETS as u64) as usize;
    let mut others = (0..PLANETS).filter(|&s| s != home_slot);
    (0..PLANETS)
        .map(|i| {
            let seed = if i == 0 {
                home
            } else {
                home.derive("system").derive_coords([i as i32, 0, 0])
            };
            let slot = if i == 0 {
                home_slot
            } else {
                others.next().unwrap_or(0)
            };
            let mut body_rng = seed.derive("body").rng();
            let language = crate::language::Language::generate(seed.derive("name"));
            let word = language.word(crate::language::Concept::Star);
            Body {
                name: word[..1].to_uppercase() + &word[1..],
                seed,
                kind: Planet::for_seed(seed).kind,
                radius: f64::from(body_rng.range_f32(1.5e6, 4.5e6)),
                // Between the Moon (3340) and Earth (5514).
                density: f64::from(body_rng.range_f32(3_300.0, 5_500.0)),
                orbit: SLOTS[slot] * AU,
            }
        })
        .collect()
}

/// Total Δv of a Hohmann transfer between circular orbits `r1` and `r2`, m/s.
#[must_use]
pub fn hohmann(r1: f64, r2: f64) -> f64 {
    let a = f64::midpoint(r1, r2);
    let v1 = (MU_STAR / r1).sqrt();
    let v2 = (MU_STAR / r2).sqrt();
    let depart = (MU_STAR * (2.0 / r1 - 1.0 / a)).sqrt() - v1;
    let arrive = v2 - (MU_STAR * (2.0 / r2 - 1.0 / a)).sqrt();
    depart.abs() + arrive.abs()
}

/// A ship design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ship {
    pub name: &'static str,
    /// Dry mass, kg (at mining scale).
    pub dry: f64,
    /// Exhaust velocity, m/s.
    pub exhaust: f64,
    /// Hydrogen tank capacity, kg (at mining scale).
    pub tank: f64,
    /// Electrolysis power at rest, W.
    pub power: f64,
}

/// A two-seat nuclear thermal shuttle: 9 t dry, 30 t of hydrogen.
pub const SHUTTLE: Ship = Ship {
    name: "NTR shuttle",
    dry: 9_000.0 * SAMPLE as f64,
    exhaust: 8_800.0,
    tank: 30_000.0 * SAMPLE as f64,
    // Bimodal reactors were designed to give 25-50 kWe at rest.
    power: 50.0e3,
};

/// Energy to split water, J/kg (enthalpy of formation, 15.9 MJ/kg, at 70 %).
pub const ELECTROLYSIS: f64 = 15.9e6 / 0.7;

/// The cost of a trip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trip {
    /// m/s.
    pub delta_v: f64,
    /// Hydrogen burnt, kg.
    pub propellant: f64,
}

impl Ship {
    /// Δv to fly from `from` to `to`, and the hydrogen it burns.
    #[must_use]
    pub fn trip(&self, from: &Body, to: &Body) -> Trip {
        let landing = if to.aerobrakes() {
            0.0
        } else {
            to.escape_velocity()
        };
        let delta_v = from.escape_velocity() + hohmann(from.orbit, to.orbit) + landing;
        let propellant = self.dry * ((delta_v / self.exhaust).exp() - 1.0);
        Trip {
            delta_v,
            propellant,
        }
    }

    /// Hydrogen made from water in `seconds` of game time, kg.
    #[must_use]
    pub fn electrolyse(&self, seconds: f64) -> f64 {
        let water = self.power / ELECTROLYSIS * seconds * f64::from(TIME_COMPRESSION);
        water * H_IN_WATER * f64::from(SAMPLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earth() -> Body {
        Body {
            name: "Earth".into(),
            seed: Seed(0),
            kind: PlanetKind::Temperate,
            radius: 6.371e6,
            density: 5514.0,
            orbit: AU,
        }
    }

    fn mars() -> Body {
        Body {
            name: "Mars".into(),
            seed: Seed(1),
            kind: PlanetKind::Desert,
            radius: 3.3895e6,
            density: 3933.0,
            orbit: 1.524 * AU,
        }
    }

    #[test]
    fn earth_and_mars_come_out_right() {
        assert!(
            (earth().gravity() - 9.82).abs() < 0.05,
            "{}",
            earth().gravity()
        );
        assert!((earth().escape_velocity() - 11_186.0).abs() < 50.0);
        assert!(
            (mars().gravity() - 3.72).abs() < 0.05,
            "{}",
            mars().gravity()
        );
        assert!((mars().escape_velocity() - 5_030.0).abs() < 50.0);
    }

    #[test]
    fn earth_to_mars_hohmann_is_5_6_km_s() {
        let dv = hohmann(AU, 1.524 * AU);
        assert!((dv - 5_590.0).abs() < 60.0, "{dv}");
        assert!((hohmann(AU, AU)).abs() < 1e-6);
        assert!((hohmann(AU, 2.0 * AU) - hohmann(2.0 * AU, AU)).abs() < 1e-6);
    }

    #[test]
    fn landing_on_air_is_free_on_vacuum_is_not() {
        let mut moon = mars();
        moon.kind = PlanetKind::Crystalline;
        let to_mars = SHUTTLE.trip(&earth(), &mars());
        let to_moon = SHUTTLE.trip(&earth(), &moon);
        assert!(mars().aerobrakes() && !moon.aerobrakes());
        assert!((to_moon.delta_v - to_mars.delta_v - mars().escape_velocity()).abs() < 1.0);
    }

    #[test]
    fn propellant_follows_tsiolkovsky() {
        let t = SHUTTLE.trip(&earth(), &mars());
        let ratio = (t.delta_v / SHUTTLE.exhaust).exp();
        assert!((t.propellant - SHUTTLE.dry * (ratio - 1.0)).abs() < 1e-6);
    }

    #[test]
    fn systems_are_deterministic_and_plausible() {
        let a = system(Seed(42));
        assert_eq!(a, system(Seed(42)));
        assert_eq!(a.len(), PLANETS);
        assert_eq!(a[0].seed, Seed(42), "home world first");
        assert_eq!(a[0].kind, Planet::for_seed(Seed(42)).kind);
        for b in &a {
            assert!(
                (0.5..25.0).contains(&b.gravity()),
                "{} g {}",
                b.name,
                b.gravity()
            );
            assert!((0.2 * AU..6.0 * AU).contains(&b.orbit));
            assert_eq!(b.kind, Planet::for_seed(b.seed).kind);
        }
        // Orbits do not collide.
        for i in 0..a.len() {
            for j in i + 1..a.len() {
                assert!((a[i].orbit - a[j].orbit).abs() > 0.1 * AU);
            }
        }
        // At least one destination is reachable on a full tank.
        assert!(
            a[1..]
                .iter()
                .any(|b| SHUTTLE.trip(&a[0], b).propellant <= SHUTTLE.tank)
        );
    }

    #[test]
    fn the_reactor_refuels_in_minutes() {
        // A full tank from water in a few real minutes of game time.
        let per_second = SHUTTLE.electrolyse(1.0);
        let minutes = SHUTTLE.tank / per_second / 60.0;
        assert!((1.0..15.0).contains(&minutes), "{minutes} min");
    }
}
