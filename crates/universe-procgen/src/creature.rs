//! Parametric characters: player skins and alien species, built from boxes.
//!
//! A model is a list of [`Part`]s in metres-as-voxels around the feet. The
//! renderer turns each part into a cuboid; limbs carry a swing phase so a
//! walk cycle needs no skeleton.

use universe_core::Seed;

/// How a part moves in the walk cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    Rigid,
    /// Swings around its top edge; `phase` 0 or 0.5 alternates limbs.
    Swing {
        phase: f32,
    },
    /// Bobs up and down (heads, antennae).
    Bob,
}

/// One box of a model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    /// Full size, in voxels.
    pub size: [f32; 3],
    /// Centre relative to the feet, in voxels.
    pub offset: [f32; 3],
    /// sRGB colour.
    pub color: [u8; 3],
    /// Emissive strength (eyes, visors, glowing markings); 0 for none.
    pub glow: f32,
    pub motion: Motion,
}

/// A complete model.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub parts: Vec<Part>,
    /// Height of the top of the model, in voxels.
    pub height: f32,
    /// Walk speed in voxels/s, so long legs stride faster.
    pub speed: f32,
}

/// Body plans aliens are drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyPlan {
    Biped,
    Quadruped,
    /// Tall, thin, many-eyed.
    Strider,
}

/// sRGB from hue, saturation, value in `[0, 1]`.
fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = h.fract();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let rgb = match h as u32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    rgb.map(|c| (c * 255.0).round() as u8)
}

fn part(size: [f32; 3], offset: [f32; 3], color: [u8; 3], motion: Motion) -> Part {
    Part {
        size,
        offset,
        color,
        glow: 0.0,
        motion,
    }
}

fn glowing(size: [f32; 3], offset: [f32; 3], color: [u8; 3], glow: f32) -> Part {
    Part {
        glow,
        ..part(size, offset, color, Motion::Bob)
    }
}

/// Finishes a model: height from its parts, speed from its stride.
fn model(parts: Vec<Part>, leg: f32) -> Model {
    let height = parts
        .iter()
        .map(|p| p.offset[1] + p.size[1] / 2.0)
        .fold(0.0, f32::max);
    Model {
        parts,
        height,
        speed: 1.5 + 3.0 * leg,
    }
}

/// Builds the player's suit from a skin seed: armour colour, trim, visor glow.
#[must_use]
pub fn player_skin(skin: Seed) -> Model {
    let mut rng = skin.derive("skin").rng();
    let hue = rng.next_f32();
    let armour = hsv(hue, rng.range_f32(0.2, 0.7), rng.range_f32(0.25, 0.6));
    let trim = hsv(hue + rng.range_f32(0.3, 0.7), 0.8, 0.9);
    let visor = hsv(rng.next_f32(), 0.9, 1.0);
    let dark = [28, 30, 38];
    let parts = vec![
        part([0.42, 0.4, 0.42], [0.0, 1.6, 0.0], armour, Motion::Bob),
        part([0.52, 0.6, 0.3], [0.0, 1.1, 0.0], armour, Motion::Rigid),
        part([0.54, 0.08, 0.32], [0.0, 0.84, 0.0], trim, Motion::Rigid),
        glowing([0.32, 0.12, 0.04], [0.0, 1.63, -0.22], visor, 4.0),
        part(
            [0.18, 0.6, 0.18],
            [-0.36, 1.1, 0.0],
            armour,
            Motion::Swing { phase: 0.5 },
        ),
        part(
            [0.18, 0.6, 0.18],
            [0.36, 1.1, 0.0],
            armour,
            Motion::Swing { phase: 0.0 },
        ),
        part(
            [0.22, 0.8, 0.22],
            [-0.13, 0.4, 0.0],
            dark,
            Motion::Swing { phase: 0.0 },
        ),
        part(
            [0.22, 0.8, 0.22],
            [0.13, 0.4, 0.0],
            dark,
            Motion::Swing { phase: 0.5 },
        ),
    ];
    model(parts, 0.8)
}

/// Builds an alien species of a planet.
#[must_use]
pub fn alien(species: Seed) -> (BodyPlan, Model) {
    let mut rng = species.derive("species").rng();
    let plan =
        [BodyPlan::Biped, BodyPlan::Quadruped, BodyPlan::Strider][(rng.next_u64() % 3) as usize];
    let s = rng.range_f32(0.6, 1.6);
    let hue = rng.next_f32();
    let skin = hsv(hue, rng.range_f32(0.3, 0.8), rng.range_f32(0.35, 0.8));
    let belly = hsv(hue + 0.08, 0.3, 0.9);
    let eye = hsv(hue + 0.5, 1.0, 1.0);
    let eyes = 1 + (rng.next_u64() % 4) as usize;
    let look = Look {
        s,
        skin,
        belly,
        eye,
        eyes,
    };
    let (parts, leg) = match plan {
        BodyPlan::Biped => biped(&look),
        BodyPlan::Quadruped => quadruped(&look),
        BodyPlan::Strider => strider(&look),
    };
    (plan, model(parts, leg))
}

/// Proportions and colours shared by every body plan.
#[derive(Clone, Copy)]
struct Look {
    s: f32,
    skin: [u8; 3],
    belly: [u8; 3],
    eye: [u8; 3],
    eyes: usize,
}

impl Look {
    /// A row of glowing eyes centred on the head's front face.
    fn eye_row(&self, parts: &mut Vec<Part>, y: f32, z: f32, width: f32) {
        for i in 0..self.eyes {
            let x = (i as f32 + 0.5) / self.eyes as f32 * width - width / 2.0;
            let size = [0.07 * self.s, 0.07 * self.s, 0.03];
            parts.push(glowing(size, [x, y, z], self.eye, 6.0));
        }
    }
}

fn biped(look: &Look) -> (Vec<Part>, f32) {
    let Look { s, skin, belly, .. } = *look;
    let mut parts = Vec::new();
    let (leg, body, head) = (0.5 * s, 0.6 * s, 0.4 * s);
    for (x, phase) in [(-0.14 * s, 0.0), (0.14 * s, 0.5)] {
        parts.push(part(
            [0.16 * s, leg, 0.16 * s],
            [x, leg / 2.0, 0.0],
            skin,
            Motion::Swing { phase },
        ));
    }
    parts.push(part(
        [0.5 * s, body, 0.35 * s],
        [0.0, leg + body / 2.0, 0.0],
        belly,
        Motion::Rigid,
    ));
    for (x, phase) in [(-0.33 * s, 0.5), (0.33 * s, 0.0)] {
        parts.push(part(
            [0.14 * s, 0.55 * s, 0.14 * s],
            [x, leg + body / 2.0, 0.0],
            skin,
            Motion::Swing { phase },
        ));
    }
    let head_y = leg + body + head / 2.0;
    parts.push(part(
        [head * 1.2, head, head],
        [0.0, head_y, 0.0],
        skin,
        Motion::Bob,
    ));
    look.eye_row(&mut parts, head_y + 0.05 * s, -head / 2.0 - 0.01, head);
    (parts, leg)
}

fn quadruped(look: &Look) -> (Vec<Part>, f32) {
    let Look { s, skin, belly, .. } = *look;
    let mut parts = Vec::new();
    let (leg, body, len) = (0.45 * s, 0.5 * s, 1.2 * s);
    for (x, z, phase) in [
        (-0.2 * s, -0.4 * s, 0.0),
        (0.2 * s, 0.4 * s, 0.0),
        (0.2 * s, -0.4 * s, 0.5),
        (-0.2 * s, 0.4 * s, 0.5),
    ] {
        parts.push(part(
            [0.16 * s, leg, 0.16 * s],
            [x, leg / 2.0, z],
            skin,
            Motion::Swing { phase },
        ));
    }
    parts.push(part(
        [0.55 * s, body, len],
        [0.0, leg + body / 2.0, 0.0],
        skin,
        Motion::Rigid,
    ));
    let head = 0.4 * s;
    let head_y = leg + body;
    parts.push(part(
        [head, head, head],
        [0.0, head_y, -len / 2.0 - head / 3.0],
        belly,
        Motion::Bob,
    ));
    look.eye_row(
        &mut parts,
        head_y + 0.05 * s,
        -len / 2.0 - head / 3.0 - head / 2.0 - 0.01,
        head,
    );
    parts.push(part(
        [0.1 * s, 0.1 * s, 0.6 * s],
        [0.0, leg + body * 0.8, len / 2.0 + 0.3 * s],
        skin,
        Motion::Bob,
    ));
    (parts, leg)
}

fn strider(look: &Look) -> (Vec<Part>, f32) {
    let Look { s, skin, belly, .. } = *look;
    let mut parts = Vec::new();
    let (leg, body, head) = (1.2 * s, 0.4 * s, 0.35 * s);
    for (x, phase) in [(-0.16 * s, 0.0), (0.16 * s, 0.5)] {
        parts.push(part(
            [0.09 * s, leg, 0.09 * s],
            [x, leg / 2.0, 0.0],
            skin,
            Motion::Swing { phase },
        ));
    }
    parts.push(part(
        [0.4 * s, body, 0.3 * s],
        [0.0, leg + body / 2.0, 0.0],
        belly,
        Motion::Rigid,
    ));
    let head_y = leg + body + head / 2.0;
    parts.push(part(
        [head * 1.6, head, head],
        [0.0, head_y, 0.0],
        skin,
        Motion::Bob,
    ));
    look.eye_row(&mut parts, head_y, -head / 2.0 - 0.01, head * 1.5);
    (parts, leg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn bounds(m: &Model) -> (f32, f32) {
        let bottom = m
            .parts
            .iter()
            .map(|p| p.offset[1] - p.size[1] / 2.0)
            .fold(f32::INFINITY, f32::min);
        let top = m
            .parts
            .iter()
            .map(|p| p.offset[1] + p.size[1] / 2.0)
            .fold(f32::NEG_INFINITY, f32::max);
        (bottom, top)
    }

    #[test]
    fn player_fits_the_collision_box() {
        for s in 0..50 {
            let m = player_skin(Seed(s));
            let (bottom, top) = bounds(&m);
            assert!(bottom.abs() < 1e-3, "feet on the ground");
            assert!((top - m.height).abs() < 1e-3);
            assert!(m.height <= 1.8 + 1e-3, "taller than the 1.8 body");
            assert!(m.parts.iter().any(|p| p.glow > 0.0), "a glowing visor");
            let swinging = m
                .parts
                .iter()
                .filter(|p| matches!(p.motion, Motion::Swing { .. }));
            assert_eq!(swinging.count(), 4, "two arms, two legs");
        }
    }

    #[test]
    fn skins_differ() {
        let colors: HashSet<_> = (0..20)
            .map(|s| player_skin(Seed(s)).parts[1].color)
            .collect();
        assert!(colors.len() > 10);
        assert_eq!(player_skin(Seed(3)), player_skin(Seed(3)));
    }

    #[test]
    fn species_vary_in_plan_and_size() {
        let species: Vec<_> = (0..60).map(|s| alien(Seed(s))).collect();
        let plans: HashSet<_> = species.iter().map(|(p, _)| *p).collect();
        assert_eq!(plans.len(), 3, "all body plans appear");
        let heights: Vec<f32> = species.iter().map(|(_, m)| m.height).collect();
        let (lo, hi) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
        assert!(hi > 1.5 * lo, "sizes {lo}..{hi}");
    }

    #[test]
    fn aliens_stand_on_their_feet() {
        for s in 0..60 {
            let (plan, m) = alien(Seed(s));
            let (bottom, top) = bounds(&m);
            assert!(bottom.abs() < 1e-3, "{plan:?} floats or sinks: {bottom}");
            assert!((top - m.height).abs() < 1e-3, "{plan:?}");
            assert!(
                m.parts.iter().any(|p| p.glow > 0.0),
                "{plan:?} has glowing eyes"
            );
            assert!(m.speed > 0.5);
            let legs = m
                .parts
                .iter()
                .filter(|p| matches!(p.motion, Motion::Swing { .. }))
                .count();
            let expected = if plan == BodyPlan::Quadruped { 4 } else { 2 };
            assert!(legs >= expected, "{plan:?} has {legs} swinging limbs");
        }
    }
}
