//! Free-running: climbing walls and pulling up over ledges.
//!
//! Pure geometry on a [`Body`] and a solid-voxel test, so the client only
//! decides *when* (keys, stamina) and these functions decide *whether*.

use crate::physics::{Body, overlaps};

/// How far in front of the body a wall still counts, voxels.
pub const REACH: f32 = 0.35;
/// Highest ledge a mantle reaches above the feet, voxels (hands over head).
pub const MANTLE: f32 = 2.6;

/// The voxel column just in front of the body along `dir` (unit, xz).
fn ahead(body: &Body, dir: [f32; 2]) -> (f64, f64) {
    let reach = f64::from(body.half[0] + REACH);
    (
        body.pos[0] + f64::from(dir[0]) * reach,
        body.pos[2] + f64::from(dir[1]) * reach,
    )
}

/// Whether a wall stands right in front of the body at chest height.
#[must_use]
pub fn wall_ahead(body: &Body, dir: [f32; 2], solid: impl Fn(i32, i32, i32) -> bool) -> bool {
    let (x, z) = ahead(body, dir);
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    let chest = body.pos[1];
    solid(x, chest.floor() as i32, z) || solid(x, (chest + 0.5).floor() as i32, z)
}

/// Whether a knee-high block stands in front with room above it: something
/// to vault over rather than climb.
#[must_use]
pub fn low_obstacle(body: &Body, dir: [f32; 2], solid: impl Fn(i32, i32, i32) -> bool) -> bool {
    let (x, z) = ahead(body, dir);
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    let feet = (body.pos[1] - f64::from(body.half[1]) + 0.01).floor() as i32;
    solid(x, feet, z) && !solid(x, feet + 1, z) && !solid(x, feet + 2, z)
}

/// Where the body would stand after pulling itself over the ledge in front
/// (centre position), if the ledge is within [`MANTLE`] of the feet and
/// there is room to stand on it.
#[must_use]
pub fn ledge(
    body: &Body,
    dir: [f32; 2],
    solid: impl Fn(i32, i32, i32) -> bool,
) -> Option<[f64; 3]> {
    let (x, z) = ahead(body, dir);
    let (cx, cz) = (x.floor() as i32, z.floor() as i32);
    let feet = body.pos[1] - f64::from(body.half[1]);
    let mut y = (feet + 0.01).floor() as i32;
    if !solid(cx, y, cz) {
        return None;
    }
    while solid(cx, y, cz) {
        y += 1;
        if f64::from(y) - feet > f64::from(MANTLE) {
            return None;
        }
    }
    let target = [
        f64::from(cx) + 0.5,
        f64::from(y) + f64::from(body.half[1]),
        f64::from(cz) + 0.5,
    ];
    let on_top = Body {
        pos: target,
        ..*body
    };
    (!overlaps(&on_top, &solid)).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: [f32; 3] = [0.3, 0.9, 0.3];

    #[test]
    fn low_obstacles_are_vaulted_not_walls() {
        let body = standing(0.5, 0.5);
        // A one-block step ahead (+x), clear above: vault.
        let step = |x: i32, y: i32, _z: i32| y < 0 || (x == 1 && y == 0);
        assert!(low_obstacle(&body, [1.0, 0.0], step));
        // A wall two blocks high: no vault.
        let wall = |x: i32, y: i32, _z: i32| y < 0 || (x == 1 && y <= 1);
        assert!(!low_obstacle(&body, [1.0, 0.0], wall));
        // Nothing ahead.
        assert!(!low_obstacle(&body, [1.0, 0.0], |_, y, _| y < 0));
    }

    /// A body standing on the floor (y = 0 is the top of the floor) at x, z.
    fn standing(x: f64, z: f64) -> Body {
        Body {
            pos: [x, 0.9, z],
            vel: [0.0; 3],
            half: HALF,
            grounded: true,
        }
    }

    /// A wall of `height` voxels whose face is at x = 2 (cells x >= 2).
    fn wall(height: i32) -> impl Fn(i32, i32, i32) -> bool {
        move |x, y, _| y < 0 || (x >= 2 && y < height)
    }

    const EAST: [f32; 2] = [1.0, 0.0];
    const WEST: [f32; 2] = [-1.0, 0.0];

    #[test]
    fn a_wall_is_seen_only_when_facing_it_up_close() {
        assert!(wall_ahead(&standing(1.6, 0.5), EAST, wall(3)));
        assert!(!wall_ahead(&standing(1.6, 0.5), WEST, wall(3)));
        assert!(!wall_ahead(&standing(0.5, 0.5), EAST, wall(3)), "too far");
    }

    #[test]
    fn mantles_onto_ledges_within_reach() {
        let body = standing(1.6, 0.5);
        let top = ledge(&body, EAST, wall(2)).expect("2 m ledge");
        assert!(
            (top[1] - (2.0 + 0.9)).abs() < 1e-6,
            "stands on top: {top:?}"
        );
        assert!(top[0] > 2.0, "moved over the edge");
        assert!(ledge(&body, EAST, wall(3)).is_none(), "3 m is too high");
        assert!(ledge(&body, WEST, wall(2)).is_none(), "nothing behind");
    }

    #[test]
    fn needs_room_on_top() {
        let body = standing(1.6, 0.5);
        // A ceiling one voxel above the ledge: no room to stand.
        let low_ceiling = |x: i32, y: i32, z: i32| wall(2)(x, y, z) || (x >= 2 && y == 3);
        assert!(ledge(&body, EAST, low_ceiling).is_none());
    }

    #[test]
    fn climbing_body_reaches_higher_ledges() {
        // Halfway up a 4 m wall, the top is within reach again.
        let mut body = standing(1.6, 0.5);
        body.pos[1] = 2.4;
        body.grounded = false;
        let top = ledge(&body, EAST, wall(4)).expect("reach top from the wall");
        assert!((top[1] - 4.9).abs() < 1e-6);
    }
}
