//! Where an amnesiac survivor wakes: open wild ground away from the cities.

use std::f32::consts::TAU;

use universe_core::Seed;

use crate::city::WorldParams;

/// Tries per ring before searching further out.
const TRIES: u32 = 64;

/// Search rings, metres from the origin: close first, wider on city worlds.
const RINGS: [(f32, f32); 3] = [(150.0, 600.0), (600.0, 2_000.0), (2_000.0, 6_000.0)];

/// The column an amnesiac survivor wakes on: wild, dry ground, preferably
/// 150-600 m out; the nearest street only if no wild ground is found.
#[must_use]
pub fn crash_site(world: &WorldParams, seed: Seed) -> (i32, i32) {
    let mut rng = seed.derive("crash").rng();
    for (near, far) in RINGS {
        for _ in 0..TRIES {
            let angle = rng.next_f32() * TAU;
            let radius = rng.range_f32(near, far);
            let (x, z) = (
                (radius * angle.cos()).round() as i32,
                (radius * angle.sin()).round() as i32,
            );
            // A flooded column's surface is the lake, above its ground.
            if !world.in_city(x, z) && world.surface_at(x, z) == world.wild_height(x, z) {
                return (x, z);
            }
        }
    }
    world.street_near(0, 0, 2048).unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_site_is_wild_and_deterministic() {
        for s in 0..16 {
            let world = WorldParams::new(Seed(s));
            let (x, z) = crash_site(&world, Seed(s));
            assert_eq!((x, z), crash_site(&world, Seed(s)));
            assert!(!world.in_city(x, z), "seed {s} wakes in a city");
            assert_eq!(
                world.surface_at(x, z),
                world.wild_height(x, z),
                "seed {s} wakes in a lake"
            );
            assert!(x * x + z * z >= 100 * 100, "seed {s} wakes at the origin");
        }
    }
}
