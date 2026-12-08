//! Parametric pixel-art palettes.
//!
//! A palette is a set of hue ramps. Each ramp follows the classic pixel-art rule
//! of hue shifting: shadows drift towards cool hues and lose saturation,
//! highlights drift towards warm hues. Colours are linear RGB in `[0, 1]`.

use universe_core::Seed;

/// Number of shades per ramp (darkest first).
pub const SHADES: usize = 5;

/// One material's shading ramp.
pub type Ramp = [[f32; 3]; SHADES];

/// A seeded set of ramps, one per material slot.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub ramps: Vec<Ramp>,
}

impl Palette {
    /// Generates `slots` ramps whose base hues are spread around a seeded harmony.
    #[must_use]
    pub fn generate(seed: Seed, slots: usize) -> Self {
        let mut rng = seed.derive("palette").rng();
        let base_hue = rng.next_f32();
        let spread = rng.range_f32(0.08, 0.33);
        let ramps = (0..slots)
            .map(|i| {
                let hue =
                    (base_hue + spread * i as f32 + rng.range_f32(-0.03, 0.03)).rem_euclid(1.0);
                let sat = rng.range_f32(0.35, 0.75);
                ramp(hue, sat)
            })
            .collect();
        Self { ramps }
    }

    /// Ramp for a material slot, wrapping around when out of range.
    #[must_use]
    pub fn ramp(&self, slot: usize) -> &Ramp {
        &self.ramps[slot % self.ramps.len()]
    }
}

fn ramp(hue: f32, sat: f32) -> Ramp {
    let mut out = [[0.0; 3]; SHADES];
    for (i, shade) in out.iter_mut().enumerate() {
        let t = i as f32 / (SHADES - 1) as f32; // 0 = shadow, 1 = highlight
        // Shadows shift towards blue (0.66), highlights towards yellow (0.16).
        let target = if t < 0.5 { 0.66 } else { 0.16 };
        let shift = (t - 0.5).abs() * 0.12;
        let h = lerp_hue(hue, target, shift);
        let s = sat * (0.75 + 0.35 * (1.0 - (t - 0.5).abs() * 2.0));
        let v = 0.18 + 0.8 * t;
        *shade = srgb_to_linear(hsv_to_rgb(h, s.min(1.0), v));
    }
    out
}

fn lerp_hue(from: f32, to: f32, t: f32) -> f32 {
    let mut d = to - from;
    if d > 0.5 {
        d -= 1.0;
    } else if d < -0.5 {
        d += 1.0;
    }
    (from + d * t).rem_euclid(1.0)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match (i as i32).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn srgb_to_linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| {
        if x <= 0.040_45 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn ramps_get_brighter() {
        let p = Palette::generate(Seed(11), 8);
        for r in &p.ramps {
            for w in r.windows(2) {
                assert!(luma(w[1]) > luma(w[0]));
            }
            assert!(r.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
        }
    }

    #[test]
    fn seeded() {
        assert_eq!(Palette::generate(Seed(1), 4), Palette::generate(Seed(1), 4));
        assert_ne!(Palette::generate(Seed(1), 4), Palette::generate(Seed(2), 4));
    }
}
