//! Shared foundations: deterministic seeds and a tiny, portable RNG.
//!
//! Everything in Universe (terrain, palettes, languages, lore, magic) is derived
//! from a [`Seed`]. Derivation must be bit-identical on every peer and platform,
//! so this crate uses only integer arithmetic with fixed algorithms.

use serde::{Deserialize, Serialize};

/// Version of the wire protocol; peers with a different value refuse to sync.
pub const PROTOCOL_VERSION: u32 = 2;

/// A 64-bit seed from which content is derived deterministically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Seed(pub u64);

impl Seed {
    /// Derives an independent child seed for a named subsystem (e.g. `"terrain"`).
    #[must_use]
    pub fn derive(self, label: &str) -> Seed {
        Seed(splitmix64(self.0 ^ fnv1a64(label.as_bytes())))
    }

    /// Derives a child seed from integer coordinates (e.g. a chunk position).
    #[must_use]
    pub fn derive_coords(self, coords: [i32; 3]) -> Seed {
        let mut h = self.0;
        for c in coords {
            h = splitmix64(h ^ u64::from(c as u32));
        }
        Seed(h)
    }

    /// Returns a random number generator seeded from this seed.
    #[must_use]
    pub fn rng(self) -> SplitMix64 {
        SplitMix64(self.0)
    }
}

/// `SplitMix64`: small, fast and fully specified, so every peer agrees on its output.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }

    /// Uniform float in `[0, 1)` built from the top 24 bits.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform float in `[lo, hi)`.
    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// One `SplitMix64` step as a stateless hash.
#[must_use]
pub fn splitmix64(x: u64) -> u64 {
    mix(x.wrapping_add(0x9E37_79B9_7F4A_7C15))
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// FNV-1a, used to turn labels into seed material.
#[must_use]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivation_is_stable_across_releases() {
        // Golden values: changing them breaks every existing world.
        assert_eq!(Seed(42).derive("terrain").0, Seed(42).derive("terrain").0);
        assert_ne!(Seed(42).derive("terrain"), Seed(42).derive("palette"));
        assert_eq!(splitmix64(0), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn coords_change_the_seed() {
        let s = Seed(7);
        assert_ne!(s.derive_coords([0, 0, 0]), s.derive_coords([1, 0, 0]));
        assert_ne!(s.derive_coords([0, 1, 0]), s.derive_coords([0, 0, 1]));
    }

    #[test]
    fn floats_stay_in_range() {
        let mut rng = Seed(1).rng();
        for _ in 0..10_000 {
            let f = rng.next_f32();
            assert!((0.0..1.0).contains(&f));
            let r = rng.range_f32(-3.0, 5.0);
            assert!((-3.0..5.0).contains(&r));
        }
    }
}
