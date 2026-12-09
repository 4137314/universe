//! Corrections on top of the clips: feet planted on uneven ground, the
//! upper body following the camera's pitch, a lean into turns.

use bevy::prelude::*;

/// Two-bone IK. Returns world-space rotation deltas `(upper, lower)`: the
/// upper about `root`, then the lower about the moved `mid`, so that
/// `mid' = root + upper * (mid - root)` and
/// `end' = mid' + lower * upper * (end - mid)` lands on `target` (or as
/// close as the chain reaches), bending toward `pole`.
#[must_use]
pub fn two_bone(root: Vec3, mid: Vec3, end: Vec3, target: Vec3, pole: Vec3) -> (Quat, Quat) {
    let (a, b) = ((mid - root).length(), (end - mid).length());
    let to = target - root;
    let dist = to.length();
    if !(dist > 1e-6 && a > 1e-6 && b > 1e-6) || !target.is_finite() {
        return (Quat::IDENTITY, Quat::IDENTITY);
    }
    let dir = to / dist;
    let d = dist.clamp((a - b).abs() + 1e-5, a + b);
    // The bend plane holds the chain and the pole; fall back to the
    // current bend, then to any perpendicular.
    let side = |v: Vec3| v - dir * v.dot(dir);
    let perp = [side(pole - root), side(mid - root), dir.any_orthonormal_vector()]
        .into_iter()
        .find(|v| v.length_squared() > 1e-10)
        .map_or(Vec3::ZERO, Vec3::normalize);
    let cos = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let new_mid = root + a * (dir * cos + perp * sin);
    let new_end = root + dir * d;
    let upper = Quat::from_rotation_arc((mid - root) / a, (new_mid - root) / a);
    let lower = Quat::from_rotation_arc(
        (upper * (end - mid)).normalize(),
        (new_end - new_mid).normalize(),
    );
    (upper, lower)
}

/// How far (m) to move a foot so it meets the ground: positive up,
/// clamped to `±max`.
#[must_use]
pub fn foot_offset(ground_y_under_foot: f32, anim_foot_y: f32, max: f32) -> f32 {
    let d = ground_y_under_foot - anim_foot_y;
    if d.is_finite() { d.clamp(-max, max) } else { 0.0 }
}

/// How a look pitch splits across `spine_02`, `spine_03` and `head`.
#[must_use]
pub fn aim_split(pitch: f32) -> (f32, f32, f32) {
    (0.3 * pitch, 0.3 * pitch, 0.4 * pitch)
}

/// Roll of the spine into a turn (rad).
#[must_use]
pub fn lean(yaw_rate: f32, speed: f32) -> f32 {
    let r = 0.05 * yaw_rate * speed;
    if r.is_finite() { r.clamp(-0.25, 0.25) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(root: Vec3, mid: Vec3, end: Vec3, (u, l): (Quat, Quat)) -> (Vec3, Vec3) {
        let m = root + u * (mid - root);
        (m, m + l * (u * (end - mid)))
    }

    #[test]
    fn ik_reaches_reachable_targets() {
        let (root, mid, end) = (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.55, 0.05), Vec3::new(0.0, 0.1, 0.0));
        for target in [Vec3::new(0.0, 0.3, 0.2), Vec3::new(0.1, 0.25, -0.1), Vec3::new(0.0, 0.2, 0.0)] {
            let r = two_bone(root, mid, end, target, Vec3::new(0.0, 0.5, 1.0));
            let (m, e) = apply(root, mid, end, r);
            assert!((e - target).length() < 1e-3, "{target}: reached {e}");
            assert!(((m - root).length() - (mid - root).length()).abs() < 1e-4, "upper keeps its length");
            assert!(((e - m).length() - (end - mid).length()).abs() < 1e-4, "lower keeps its length");
        }
    }

    #[test]
    fn ik_unreachable_straightens() {
        let (root, mid, end) = (Vec3::ZERO, Vec3::new(0.0, -0.5, 0.1), Vec3::new(0.0, -1.0, 0.0));
        let target = Vec3::new(3.0, -3.0, 0.0);
        let r = two_bone(root, mid, end, target, Vec3::Z);
        assert!(r.0.is_finite() && r.1.is_finite());
        let (m, e) = apply(root, mid, end, r);
        let dir = target.normalize();
        assert!((m.normalize() - dir).length() < 1e-3, "upper points at the target");
        assert!(((e - m).normalize() - dir).length() < 1e-3, "lower continues straight");
        // Degenerate input: target on the root.
        let r = two_bone(root, mid, end, root, Vec3::Z);
        assert!(r.0.is_finite() && r.1.is_finite());
    }

    #[test]
    fn ik_bends_toward_pole() {
        let (root, mid, end) = (Vec3::ZERO, Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.0, -1.0, 0.0));
        let target = Vec3::new(0.0, -0.7, 0.0);
        for pole in [Vec3::Z, -Vec3::Z, Vec3::X] {
            let (m, _) = apply(root, mid, end, two_bone(root, mid, end, target, pole));
            assert!(m.dot(pole) > 0.1, "pole {pole}: knee at {m}");
        }
    }

    #[test]
    fn foot_offset_clamps() {
        assert!((foot_offset(0.2, 0.0, 0.35) - 0.2).abs() < 1e-6);
        assert!((foot_offset(-0.1, 0.0, 0.35) + 0.1).abs() < 1e-6);
        assert!((foot_offset(2.0, 0.0, 0.35) - 0.35).abs() < 1e-6);
        assert!((foot_offset(-2.0, 0.0, 0.35) + 0.35).abs() < 1e-6);
        assert!(foot_offset(f32::NAN, 0.0, 0.35).abs() < 1e-6);
    }

    #[test]
    fn aim_split_sums_to_pitch() {
        for p in [-1.2, -0.3, 0.0, 0.5, 1.4] {
            let (a, b, c) = aim_split(p);
            assert!((a + b + c - p).abs() < 1e-6);
            assert!((a - 0.3 * p).abs() < 1e-6 && (b - 0.3 * p).abs() < 1e-6 && (c - 0.4 * p).abs() < 1e-6);
        }
    }

    #[test]
    fn lean_clamps_and_is_zero_standing() {
        assert!(lean(3.0, 0.0).abs() < f32::EPSILON);
        assert!((lean(1.0, 2.0) - 0.1).abs() < 1e-6);
        assert!((lean(10.0, 7.5) - 0.25).abs() < 1e-6);
        assert!((lean(-10.0, 7.5) + 0.25).abs() < 1e-6);
        assert!(lean(f32::NAN, 1.0).abs() < f32::EPSILON);
    }
}
