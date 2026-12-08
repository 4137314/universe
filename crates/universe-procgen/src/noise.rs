//! Deterministic lattice value noise and fractal Brownian motion.

use universe_core::{Seed, splitmix64};

fn lattice(seed: Seed, x: i32, y: i32) -> f32 {
    let h = splitmix64(seed.0 ^ (u64::from(x as u32) << 32 | u64::from(y as u32)));
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn smooth(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// 2D value noise in `[0, 1]`.
#[must_use]
pub fn value2(seed: Seed, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (ix, iy) = (x0 as i32, y0 as i32);
    let (tx, ty) = (smooth(x - x0), smooth(y - y0));
    let a = lattice(seed, ix, iy);
    let b = lattice(seed, ix + 1, iy);
    let c = lattice(seed, ix, iy + 1);
    let d = lattice(seed, ix + 1, iy + 1);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    top + (bottom - top) * ty
}

/// Fractal noise parameters.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Fbm {
    pub octaves: u32,
    pub frequency: f32,
    pub lacunarity: f32,
    pub gain: f32,
}

impl Default for Fbm {
    fn default() -> Self {
        Self {
            octaves: 5,
            frequency: 1.0 / 96.0,
            lacunarity: 2.0,
            gain: 0.5,
        }
    }
}

impl Fbm {
    /// Sums octaves of [`value2`]; the result is normalised to `[0, 1]`.
    #[must_use]
    pub fn sample(&self, seed: Seed, x: f32, y: f32) -> f32 {
        let (mut sum, mut norm, mut amp, mut freq) = (0.0, 0.0, 1.0, self.frequency);
        for octave in 0..self.octaves {
            let s = seed.derive_coords([octave as i32, 0, 0]);
            sum += amp * value2(s, x * freq, y * freq);
            norm += amp;
            amp *= self.gain;
            freq *= self.lacunarity;
        }
        if norm > 0.0 { sum / norm } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_bounded() {
        let fbm = Fbm::default();
        for i in 0..2_000 {
            let (x, y) = (i as f32 * 0.37 - 300.0, i as f32 * 1.13 - 50.0);
            let v = fbm.sample(Seed(9), x, y);
            assert!((0.0..=1.0).contains(&v), "{v}");
            assert!((v - fbm.sample(Seed(9), x, y)).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn continuous_across_lattice_cells() {
        let a = value2(Seed(3), 4.999_9, 2.5);
        let b = value2(Seed(3), 5.000_1, 2.5);
        assert!((a - b).abs() < 1e-3);
    }
}
