//! Weapons and projectile flight.
//!
//! Projectiles follow real point-mass ballistics: gravity of the planet and
//! quadratic air drag `F = ½ ρ v² C_d A`. Damage scales with the kinetic
//! energy delivered on impact. Beam weapons travel in a straight line and
//! deliver their pulse energy.

/// How a weapon throws energy at things.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A chemical or electromagnetic gun firing a solid slug.
    Slug {
        /// Projectile mass, kg.
        mass: f32,
        /// Muzzle velocity, m/s.
        velocity: f32,
        /// Projectile diameter, m.
        caliber: f32,
        /// Drag coefficient (a spitzer bullet is ~0.3).
        drag: f32,
    },
    /// A pulsed laser: straight, instant, energy per pulse in joules.
    Beam { energy: f32 },
}

/// A weapon design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weapon {
    pub name: &'static str,
    pub kind: Kind,
    /// Seconds between shots.
    pub cycle: f32,
    /// Suit energy per shot (electric weapons), in the EN bar's units.
    pub energy_cost: f32,
    /// Uses cartridges from the cargo.
    pub needs_ammo: bool,
    /// Rounds a magazine holds; 0 for weapons fed by the suit.
    pub magazine: u16,
}

/// The weapons in the game, from real designs.
pub const PISTOL: Weapon = Weapon {
    name: "9 mm pistol",
    kind: Kind::Slug {
        mass: 0.008,
        velocity: 360.0,
        caliber: 0.009,
        drag: 0.3,
    },
    cycle: 0.25,
    energy_cost: 0.0,
    needs_ammo: true,
    magazine: 15,
};
pub const RIFLE: Weapon = Weapon {
    name: "5.56 mm rifle",
    kind: Kind::Slug {
        mass: 0.004,
        velocity: 940.0,
        caliber: 0.0057,
        drag: 0.3,
    },
    cycle: 0.1,
    energy_cost: 0.0,
    needs_ammo: true,
    magazine: 30,
};
pub const COILGUN: Weapon = Weapon {
    name: "coilgun",
    kind: Kind::Slug {
        mass: 0.02,
        velocity: 2_000.0,
        caliber: 0.012,
        drag: 0.25,
    },
    cycle: 1.2,
    energy_cost: 12.0,
    needs_ammo: false,
    magazine: 0,
};
pub const LASER: Weapon = Weapon {
    name: "pulse laser",
    kind: Kind::Beam { energy: 8_000.0 },
    cycle: 0.5,
    energy_cost: 6.0,
    needs_ammo: false,
    magazine: 0,
};

pub const WEAPONS: [Weapon; 4] = [PISTOL, RIFLE, COILGUN, LASER];

/// A weapon as an item kind (hashable, orderable, saveable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Arm {
    Pistol,
    Rifle,
    Coilgun,
    Laser,
}

impl Arm {
    pub const ALL: [Arm; 4] = [Arm::Pistol, Arm::Rifle, Arm::Coilgun, Arm::Laser];

    #[must_use]
    pub fn weapon(self) -> &'static Weapon {
        match self {
            Arm::Pistol => &PISTOL,
            Arm::Rifle => &RIFLE,
            Arm::Coilgun => &COILGUN,
            Arm::Laser => &LASER,
        }
    }

    /// Stable lowercase id.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Arm::Pistol => "pistol",
            Arm::Rifle => "rifle",
            Arm::Coilgun => "coilgun",
            Arm::Laser => "laser",
        }
    }
}

/// Joules of impact energy per point of damage (a creature has ~100).
pub const JOULES_PER_DAMAGE: f32 = 15.0;

impl Weapon {
    /// Muzzle energy, J.
    #[must_use]
    pub fn muzzle_energy(&self) -> f32 {
        match self.kind {
            Kind::Slug { mass, velocity, .. } => 0.5 * mass * velocity * velocity,
            Kind::Beam { energy } => energy,
        }
    }
}

/// What a shot hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Impact {
    /// A solid voxel.
    Voxel { cell: [i32; 3], at: [f32; 3] },
    /// Target number `index` from the list given to [`fire`].
    Target {
        index: usize,
        at: [f32; 3],
        energy: f32,
    },
}

/// A target: a sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sphere {
    pub centre: [f32; 3],
    pub radius: f32,
}

/// The result of a shot: the path for drawing a tracer, and the impact.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub path: Vec<[f32; 3]>,
    pub impact: Option<Impact>,
}

/// Integration step for slugs, s (well under a metre per step).
const DT: f32 = 0.000_5;
/// Longest a slug is followed, s.
const MAX_FLIGHT: f32 = 3.0;

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

fn len(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Distance along unit `d` from `o` to where it enters sphere `s`, if within `max`.
fn sphere_t(o: [f32; 3], d: [f32; 3], max: f32, s: &Sphere) -> Option<f32> {
    let oc = [o[0] - s.centre[0], o[1] - s.centre[1], o[2] - s.centre[2]];
    let b = oc[0] * d[0] + oc[1] * d[1] + oc[2] * d[2];
    let c = oc[0] * oc[0] + oc[1] * oc[1] + oc[2] * oc[2] - s.radius * s.radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    let t = if t < 0.0 && c <= 0.0 { 0.0 } else { t };
    (0.0..=max).contains(&t).then_some(t)
}

/// Distance along unit `d` from `o` to where it enters unit cell `cell`.
fn cell_t(o: [f32; 3], d: [f32; 3], cell: [i32; 3]) -> f32 {
    let mut t_enter = 0.0_f32;
    for a in 0..3 {
        if d[a].abs() > 1e-9 {
            let lo = (cell[a] as f32 - o[a]) / d[a];
            let hi = (cell[a] as f32 + 1.0 - o[a]) / d[a];
            t_enter = t_enter.max(lo.min(hi));
        }
    }
    t_enter
}

/// The first thing along a straight segment: a voxel or a target.
fn first_hit(
    o: [f32; 3],
    d: [f32; 3],
    max: f32,
    targets: &[Sphere],
    solid: &impl Fn(i32, i32, i32) -> bool,
) -> Option<(f32, Result<usize, [i32; 3]>)> {
    let wall = crate::physics::raycast(o.map(f64::from), d, max, solid)
        .map(|hit| (cell_t(o, d, hit.cell), Err(hit.cell)));
    let target = targets
        .iter()
        .enumerate()
        .filter_map(|(i, s)| sphere_t(o, d, max, s).map(|t| (t, Ok(i))))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match (wall, target) {
        (Some(w), Some(t)) => Some(if t.0 <= w.0 { t } else { w }),
        (w, t) => w.or(t),
    }
}

/// Flies a shot from `origin` along unit `dir` for at most `range` metres,
/// through air of density `rho` (kg/m³) under `gravity` (m/s², down).
#[allow(clippy::too_many_arguments, reason = "a shot has that many inputs")]
#[must_use]
pub fn fire(
    weapon: &Weapon,
    origin: [f32; 3],
    dir: [f32; 3],
    range: f32,
    gravity: f32,
    rho: f32,
    targets: &[Sphere],
    solid: impl Fn(i32, i32, i32) -> bool,
) -> Shot {
    let (mass, velocity, caliber, drag) = match weapon.kind {
        Kind::Beam { energy } => {
            let hit = first_hit(origin, dir, range, targets, &solid);
            let end = add(origin, dir, hit.map_or(range, |h| h.0));
            let impact = hit.map(|(_, what)| match what {
                Ok(index) => Impact::Target {
                    index,
                    at: end,
                    energy,
                },
                Err(cell) => Impact::Voxel { cell, at: end },
            });
            return Shot {
                path: vec![origin, end],
                impact,
            };
        }
        Kind::Slug {
            mass,
            velocity,
            caliber,
            drag,
        } => (mass, velocity, caliber, drag),
    };
    let area = std::f32::consts::PI * (caliber / 2.0).powi(2);
    // Drag deceleration per unit speed squared.
    let k = 0.5 * rho * drag * area / mass;
    let mut p = origin;
    let mut v = dir.map(|c| c * velocity);
    let mut travelled = 0.0;
    let mut path = vec![origin];
    let mut t = 0.0;
    while t < MAX_FLIGHT && travelled < range {
        let speed = len(v);
        let a = [
            -k * speed * v[0],
            -k * speed * v[1] - gravity,
            -k * speed * v[2],
        ];
        let next_v = add(v, a, DT);
        let step = add([0.0; 3], next_v, DT);
        let step_len = len(step);
        if step_len < 1e-6 {
            break;
        }
        let d = step.map(|c| c / step_len);
        if let Some((hit_t, what)) = first_hit(p, d, step_len, targets, &solid) {
            let at = add(p, d, hit_t);
            path.push(at);
            let energy = 0.5 * mass * len(next_v).powi(2);
            let impact = match what {
                Ok(index) => Impact::Target { index, at, energy },
                Err(cell) => Impact::Voxel { cell, at },
            };
            return Shot {
                path,
                impact: Some(impact),
            };
        }
        p = add(p, step, 1.0);
        v = next_v;
        travelled += step_len;
        t += DT;
        if path.len() < 64 && ((t / DT) as u32).is_multiple_of(40) {
            path.push(p);
        }
    }
    path.push(p);
    Shot { path, impact: None }
}

/// Damage dealt by `energy` joules.
#[must_use]
pub fn damage(energy: f32) -> f32 {
    energy / JOULES_PER_DAMAGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magazines_follow_real_capacities() {
        // Beretta 92FS-style double-stack 9 mm: 15; STANAG 5.56 mm box: 30.
        assert_eq!(PISTOL.magazine, 15);
        assert_eq!(RIFLE.magazine, 30);
        // Electric weapons draw on the suit: nothing to reload.
        assert_eq!(COILGUN.magazine, 0);
        assert_eq!(LASER.magazine, 0);
    }

    const AIR: f32 = 1.225;
    const G: f32 = 9.81;

    fn open(_: i32, _: i32, _: i32) -> bool {
        false
    }

    #[test]
    fn muzzle_energies_match_handbooks() {
        assert!((PISTOL.muzzle_energy() - 518.4).abs() < 1.0);
        assert!((1_700.0..1_800.0).contains(&RIFLE.muzzle_energy()));
        assert!((COILGUN.muzzle_energy() - 40_000.0).abs() < 1.0);
    }

    #[test]
    fn bullets_drop_and_slow_down() {
        // A target 100 m downrange, centred on the bore line.
        let target = Sphere {
            centre: [100.0, 0.0, 0.0],
            radius: 2.0,
        };
        let shot = fire(
            &RIFLE,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            300.0,
            G,
            AIR,
            &[target],
            open,
        );
        let Some(Impact::Target { at, energy, .. }) = shot.impact else {
            panic!("missed: {:?}", shot.impact);
        };
        // Drop over 100 m at ~900 m/s: ½ g t² with t ≈ 0.11 s ≈ 6 cm.
        assert!((-0.1..-0.03).contains(&at[1]), "drop {}", at[1]);
        // Drag bleeds energy but a rifle keeps most of it at 100 m.
        let e0 = RIFLE.muzzle_energy();
        assert!(energy < e0 && energy > 0.7 * e0, "{energy} of {e0}");
    }

    #[test]
    fn no_air_no_drag() {
        let target = Sphere {
            centre: [100.0, 0.0, 0.0],
            radius: 2.0,
        };
        let shot = fire(
            &PISTOL,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            300.0,
            G,
            0.0,
            &[target],
            open,
        );
        let Some(Impact::Target { energy, .. }) = shot.impact else {
            panic!();
        };
        // Only gravity: energy even grows slightly as it falls.
        assert!(energy >= PISTOL.muzzle_energy() - 1.0);
    }

    #[test]
    fn walls_stop_shots_before_targets() {
        let wall = |x: i32, _: i32, _: i32| x == 10;
        let target = Sphere {
            centre: [20.0, 0.0, 0.0],
            radius: 1.0,
        };
        let shot = fire(
            &RIFLE,
            [0.5, 0.5, 0.5],
            [1.0, 0.0, 0.0],
            100.0,
            G,
            AIR,
            &[target],
            wall,
        );
        assert!(
            matches!(
                shot.impact,
                Some(Impact::Voxel {
                    cell: [10, 0, 0],
                    ..
                })
            ),
            "{:?}",
            shot.impact
        );
    }

    #[test]
    fn beams_are_straight_and_keep_their_energy() {
        let target = Sphere {
            centre: [50.0, 0.0, 0.0],
            radius: 0.5,
        };
        let shot = fire(
            &LASER,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            200.0,
            G,
            AIR,
            &[target],
            open,
        );
        let Some(Impact::Target {
            index: 0,
            at,
            energy,
        }) = shot.impact
        else {
            panic!();
        };
        assert!(at[1].abs() < 1e-3);
        assert!((energy - 8_000.0).abs() < 1e-3);
    }

    #[test]
    fn nearest_target_is_hit() {
        let far = Sphere {
            centre: [30.0, 0.0, 0.0],
            radius: 1.0,
        };
        let near = Sphere {
            centre: [15.0, 0.0, 0.0],
            radius: 1.0,
        };
        let shot = fire(
            &LASER,
            [0.0; 3],
            [1.0, 0.0, 0.0],
            100.0,
            G,
            AIR,
            &[far, near],
            open,
        );
        assert!(matches!(shot.impact, Some(Impact::Target { index: 1, .. })));
    }

    #[test]
    fn a_pistol_needs_a_few_hits_a_rifle_one() {
        assert!(damage(PISTOL.muzzle_energy()) < 50.0);
        assert!(damage(RIFLE.muzzle_energy()) > 100.0);
    }
}
