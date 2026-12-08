//! Axis-aligned box physics against the voxel grid.
//!
//! Engine-free so it is unit-tested and identical on every peer. Voxel cell
//! `(x, y, z)` occupies `[x, x+1) × [y, y+1) × [z, z+1)`.

use crate::city::WorldParams;

/// A moving axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// Centre of the box, in f64: f32 loses the sub-millimetre contact
    /// tolerance a few thousand voxels from the origin.
    pub pos: [f64; 3],
    pub vel: [f32; 3],
    /// Half extents.
    pub half: [f32; 3],
    /// Standing on something after the last step.
    pub grounded: bool,
}

/// Largest move along one axis per sub-step; below one voxel, so nothing tunnels.
const MAX_SUBSTEP: f32 = 0.25;
/// Tolerance that keeps a box resting exactly on a face from overlapping it.
const EPS: f64 = 1e-4;

/// Advances a body by `dt` seconds under `gravity`, sliding along solid cells.
/// Axes are resolved separately (Y first), so the body slides along walls.
pub fn step(body: &mut Body, dt: f32, gravity: f32, solid: impl Fn(i32, i32, i32) -> bool) {
    body.grounded = false;
    body.vel[1] -= gravity * dt;
    let delta = body.vel.map(|v| v * dt);
    let longest = delta.iter().fold(0.0_f32, |m, d| m.max(d.abs()));
    let substeps = (longest / MAX_SUBSTEP).ceil().max(1.0) as u32;
    for _ in 0..substeps {
        for axis in [1, 0, 2] {
            if body.vel[axis] == 0.0 {
                continue;
            }
            body.pos[axis] += f64::from(delta[axis] / substeps as f32);
            resolve(body, axis, &solid);
        }
    }
}

/// Pushes the body out of any solid cell it overlaps along `axis`.
fn resolve(body: &mut Body, axis: usize, solid: &impl Fn(i32, i32, i32) -> bool) {
    let lo = |a: usize| (body.pos[a] - f64::from(body.half[a]) + EPS).floor() as i32;
    let hi = |a: usize| (body.pos[a] + f64::from(body.half[a]) - EPS).floor() as i32;
    let moving_up = body.vel[axis] > 0.0;
    let mut hit: Option<i32> = None;
    for x in lo(0)..=hi(0) {
        for y in lo(1)..=hi(1) {
            for z in lo(2)..=hi(2) {
                if solid(x, y, z) {
                    let c = [x, y, z][axis];
                    hit = Some(match hit {
                        None => c,
                        Some(h) if moving_up => h.min(c),
                        Some(h) => h.max(c),
                    });
                }
            }
        }
    }
    if let Some(cell) = hit {
        let half = f64::from(body.half[axis]);
        body.pos[axis] = if moving_up {
            f64::from(cell) - half
        } else {
            f64::from(cell + 1) + half
        };
        if axis == 1 && !moving_up {
            body.grounded = true;
        }
        body.vel[axis] = 0.0;
    }
}

/// Whether the body currently overlaps any solid cell.
#[must_use]
pub fn overlaps(body: &Body, solid: impl Fn(i32, i32, i32) -> bool) -> bool {
    let lo = |a: usize| (body.pos[a] - f64::from(body.half[a]) + EPS).floor() as i32;
    let hi = |a: usize| (body.pos[a] + f64::from(body.half[a]) - EPS).floor() as i32;
    (lo(0)..=hi(0)).any(|x| (lo(1)..=hi(1)).any(|y| (lo(2)..=hi(2)).any(|z| solid(x, y, z))))
}

/// Centre of a body of `half_height` standing on the surface of column `(x, z)`.
#[must_use]
pub fn spawn_point(world: &WorldParams, x: i32, z: i32, half_height: f32) -> [f64; 3] {
    let feet = f64::from(world.surface_at(x, z) + 1);
    [
        f64::from(x) + 0.5,
        feet + f64::from(half_height),
        f64::from(z) + 0.5,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_core::Seed;

    const HALF: [f32; 3] = [0.3, 0.9, 0.3];

    fn body(pos: [f64; 3], vel: [f32; 3]) -> Body {
        Body {
            pos,
            vel,
            half: HALF,
            grounded: false,
        }
    }

    fn floor(_x: i32, y: i32, _z: i32) -> bool {
        y < 1
    }

    #[test]
    fn falls_and_lands() {
        let mut b = body([0.5, 5.0, 0.5], [0.0, 0.0, 0.0]);
        for _ in 0..240 {
            step(&mut b, 1.0 / 60.0, 24.0, floor);
        }
        assert!(b.grounded);
        assert!(b.vel[1].abs() < f32::EPSILON);
        assert!(
            (b.pos[1] - f64::from(HALF[1]) - 1.0).abs() < 1e-3,
            "feet at {}",
            b.pos[1] - f64::from(HALF[1])
        );
    }

    #[test]
    fn walls_block() {
        let wall = |x: i32, y: i32, _z: i32| y < 1 || x >= 3;
        let mut b = body([0.5, 1.0 + f64::from(HALF[1]), 0.5], [5.0, 0.0, 0.0]);
        for _ in 0..120 {
            b.vel[0] = 5.0;
            step(&mut b, 1.0 / 60.0, 24.0, wall);
        }
        assert!(
            (b.pos[0] + f64::from(HALF[0]) - 3.0).abs() < 1e-3,
            "right face at {}",
            b.pos[0] + f64::from(HALF[0])
        );
    }

    #[test]
    fn walls_block_far_from_origin() {
        for origin in [3000, 20_000] {
            let wall = move |x: i32, y: i32, _z: i32| y < 1 || x >= origin + 3;
            let start = f64::from(origin) + 0.5;
            let mut b = body([start, 1.0 + f64::from(HALF[1]), 0.5], [5.0, 0.0, 0.0]);
            for _ in 0..240 {
                b.vel[0] = 5.0;
                step(&mut b, 1.0 / 60.0, 24.0, wall);
            }
            let feet = b.pos[1] - f64::from(HALF[1]);
            assert!(
                (feet - 1.0).abs() < 1e-3,
                "climbed the wall at {origin}: feet {feet}"
            );
            assert!((b.pos[0] + f64::from(HALF[0]) - f64::from(origin + 3)).abs() < 1e-3);
        }
    }

    #[test]
    fn overlap_detects_embedded_bodies_only() {
        let resting = body([0.5, 1.0 + f64::from(HALF[1]), 0.5], [0.0; 3]);
        assert!(
            !overlaps(&resting, floor),
            "touching the floor is not overlapping"
        );
        let sunk = body([0.5, 0.5 + f64::from(HALF[1]), 0.5], [0.0; 3]);
        assert!(overlaps(&sunk, floor));
    }

    #[test]
    fn no_tunneling_on_big_dt() {
        let thin = |_x: i32, y: i32, _z: i32| y == 0;
        let mut b = body([0.5, 3.0, 0.5], [0.0, -200.0, 0.0]);
        step(&mut b, 0.5, 24.0, thin);
        assert!(
            b.pos[1] - f64::from(HALF[1]) >= 1.0 - 1e-3,
            "fell through: feet at {}",
            b.pos[1] - f64::from(HALF[1])
        );
        assert!(b.grounded);
    }

    #[test]
    fn spawn_is_free() {
        for seed in 1..=8 {
            let w = WorldParams::new(Seed(seed));
            let p = spawn_point(&w, 0, 0, HALF[1]);
            let feet = (p[1] - f64::from(HALF[1])).floor() as i32;
            for y in feet..=(p[1] + f64::from(HALF[1])).floor() as i32 {
                assert!(
                    !w.voxel_at(0, y, 0).is_solid(),
                    "seed {seed}: body overlaps y={y}"
                );
            }
            assert!(
                w.voxel_at(0, feet - 1, 0).is_solid(),
                "seed {seed}: nothing under feet"
            );
        }
    }
}
