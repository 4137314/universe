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
    step_climbing(body, dt, gravity, 0.0, solid);
}

/// Like [`step`], but a grounded body walking into a ledge at most
/// `step_height` tall climbs onto it instead of stopping.
pub fn step_climbing(
    body: &mut Body,
    dt: f32,
    gravity: f32,
    step_height: f32,
    solid: impl Fn(i32, i32, i32) -> bool,
) {
    let mut can_climb = body.grounded && step_height > 0.0;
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
            let before = *body;
            body.pos[axis] += f64::from(delta[axis] / substeps as f32);
            let blocked = resolve(body, axis, &solid);
            if blocked && axis != 1 && can_climb {
                // Retry the move from `step_height` higher; keep it if the
                // raised box is free, and let gravity settle it on the ledge.
                let mut raised = before;
                raised.pos[1] += f64::from(step_height);
                if !overlaps(&raised, &solid) {
                    raised.pos[axis] += f64::from(delta[axis] / substeps as f32);
                    if !overlaps(&raised, &solid) {
                        raised.vel[1] = raised.vel[1].min(0.0);
                        *body = raised;
                        can_climb = false;
                    }
                }
            }
        }
    }
}

/// Pushes the body out of any solid cell it overlaps along `axis`; returns
/// whether it hit one.
fn resolve(body: &mut Body, axis: usize, solid: &impl Fn(i32, i32, i32) -> bool) -> bool {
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
    hit.is_some()
}

/// Whether the body currently overlaps any solid cell.
#[must_use]
pub fn overlaps(body: &Body, solid: impl Fn(i32, i32, i32) -> bool) -> bool {
    let lo = |a: usize| (body.pos[a] - f64::from(body.half[a]) + EPS).floor() as i32;
    let hi = |a: usize| (body.pos[a] + f64::from(body.half[a]) - EPS).floor() as i32;
    (lo(0)..=hi(0)).any(|x| (lo(1)..=hi(1)).any(|y| (lo(2)..=hi(2)).any(|z| solid(x, y, z))))
}

/// The first solid cell a ray meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub cell: [i32; 3],
    /// Unit normal of the face the ray entered through (where to place a block).
    pub normal: [i32; 3],
}

/// Walks the voxel grid along a ray (Amanatides–Woo) up to `max` voxels.
#[must_use]
pub fn raycast(
    origin: [f64; 3],
    dir: [f32; 3],
    max: f32,
    solid: impl Fn(i32, i32, i32) -> bool,
) -> Option<Hit> {
    let len = dir.iter().map(|d| d * d).sum::<f32>().sqrt();
    if len == 0.0 {
        return None;
    }
    let d = dir.map(|v| f64::from(v / len));
    let mut cell = origin.map(|o| o.floor() as i32);
    let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
    // Ray length to cross one cell on each axis, and to the first boundary.
    let delta = d.map(|v| {
        if v == 0.0 {
            f64::INFINITY
        } else {
            1.0 / v.abs()
        }
    });
    let mut t_max: [f64; 3] = std::array::from_fn(|a| {
        let frac = origin[a] - origin[a].floor();
        let to_edge = if d[a] > 0.0 { 1.0 - frac } else { frac };
        to_edge * delta[a]
    });
    let mut normal = [0; 3];
    let mut t = 0.0;
    while t <= f64::from(max) {
        if solid(cell[0], cell[1], cell[2]) {
            return Some(Hit { cell, normal });
        }
        let a = (0..3)
            .min_by(|&i, &j| t_max[i].total_cmp(&t_max[j]))
            .unwrap_or(0);
        t = t_max[a];
        t_max[a] += delta[a];
        cell[a] += step[a];
        normal = [0; 3];
        normal[a] = -step[a];
    }
    None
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

/// Height of the floor under a point: the top of the first solid voxel at or
/// below `y` in column `(x, z)`, looking at most `depth` voxels down.
#[must_use]
pub fn ground_below(
    x: i32,
    y: f64,
    z: i32,
    depth: i32,
    solid: impl Fn(i32, i32, i32) -> bool,
) -> Option<f64> {
    // The cell the feet are in; a hair of tolerance keeps "standing on" stable.
    let start = (y - 1e-6).floor() as i32;
    (0..depth)
        .map(|d| start - d)
        .find(|&cy| solid(x, cy, z))
        .map(|cy| f64::from(cy + 1))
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
    fn ray_hits_the_floor_from_above() {
        let hit = raycast([0.5, 3.5, 0.5], [0.0, -1.0, 0.0], 10.0, floor).unwrap();
        assert_eq!(
            hit,
            Hit {
                cell: [0, 0, 0],
                normal: [0, 1, 0]
            }
        );
    }

    #[test]
    fn ray_hits_a_wall_diagonally() {
        let wall = |x: i32, _y: i32, _z: i32| x >= 5;
        let hit = raycast([0.5, 0.5, 0.5], [1.0, 0.0, 0.6], 20.0, wall).unwrap();
        assert_eq!(hit.cell[0], 5);
        assert_eq!(hit.normal, [-1, 0, 0]);
        assert_eq!(hit.cell[2], (0.5 + 4.5 * 0.6_f64).floor() as i32);
    }

    #[test]
    fn ray_respects_its_reach() {
        assert_eq!(raycast([0.5, 9.5, 0.5], [0.0, -1.0, 0.0], 4.0, floor), None);
        let far = 20_000.5;
        let hit = raycast([far, 3.5, far], [0.0, -1.0, 0.0], 10.0, floor).unwrap();
        assert_eq!(hit.cell, [20_000, 0, 20_000]);
    }

    fn walk_into(ledge: i32, frames: usize) -> Body {
        // Floor everywhere, plus a ledge `ledge` voxels tall from x = 3 on.
        let world = move |x: i32, y: i32, _z: i32| y < 1 || (x >= 3 && y < 1 + ledge);
        let mut b = body([0.5, 1.0 + f64::from(HALF[1]), 0.5], [0.0; 3]);
        b.grounded = true;
        for _ in 0..frames {
            b.vel[0] = 4.5;
            step_climbing(&mut b, 1.0 / 60.0, 24.0, 1.05, world);
        }
        b
    }

    #[test]
    fn walking_climbs_one_voxel_steps() {
        let b = walk_into(1, 120);
        let feet = b.pos[1] - f64::from(HALF[1]);
        assert!((feet - 2.0).abs() < 1e-3, "feet at {feet}");
        assert!(b.pos[0] > 4.0, "kept walking: x {}", b.pos[0]);
        assert!(b.grounded);
    }

    #[test]
    fn walls_two_voxels_tall_still_block() {
        let b = walk_into(2, 120);
        let feet = b.pos[1] - f64::from(HALF[1]);
        assert!((feet - 1.0).abs() < 1e-3, "climbed a wall: feet {feet}");
        assert!((b.pos[0] + f64::from(HALF[0]) - 3.0).abs() < 1e-3);
    }

    #[test]
    fn airborne_bodies_do_not_step() {
        let world = |x: i32, y: i32, _z: i32| y < 1 || (x >= 3 && y < 2);
        let mut b = body([2.65, 1.5 + f64::from(HALF[1]), 0.5], [4.5, 0.0, 0.0]);
        b.grounded = false;
        step_climbing(&mut b, 1.0 / 60.0, 24.0, 1.05, world);
        assert!(
            (b.pos[0] + f64::from(HALF[0]) - 3.0).abs() < 1e-3,
            "x {}",
            b.pos[0]
        );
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

    #[test]
    fn ground_below_follows_dug_holes() {
        // Floor at y = 0 everywhere except a 3-deep hole in column (0, 0).
        let solid = |x: i32, y: i32, z: i32| if (x, z) == (0, 0) { y <= -3 } else { y <= 0 };
        assert_eq!(ground_below(1, 1.0, 0, 16, solid), Some(1.0));
        assert_eq!(ground_below(0, 1.0, 0, 16, solid), Some(-2.0));
        // Standing exactly on a floor counts as on it, not below it.
        assert_eq!(ground_below(1, 1.0 + 1e-9, 0, 16, solid), Some(1.0));
        // Nothing within reach: no floor.
        assert_eq!(ground_below(0, 1.0, 0, 2, solid), None);
    }
}
