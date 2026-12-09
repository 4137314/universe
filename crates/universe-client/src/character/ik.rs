//! Corrections on top of the clips: feet planted on uneven ground, the
//! upper body following the camera's pitch, a lean into turns.

use std::collections::HashMap;

use bevy::prelude::*;
use universe_procgen::physics::ground_below;
use universe_render::WorldGen;

use super::rig::Survivor;

/// The deepest a foot reaches below, or the pelvis drops to, m.
const REACH: f32 = 0.35;
/// Time constant of foot and pelvis corrections, s.
const SETTLE: f32 = 0.08;
/// The steepest the upper body follows the camera, rad.
const AIM_LIMIT: f32 = 1.2;

/// A survivor's bones by name (filled when its scene spawns).
#[derive(Component, Debug, Default, Clone)]
pub struct Skeleton(pub HashMap<&'static str, Entity>);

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
    // Written positively so NaN lengths also bail out.
    let usable = dist > 1e-6 && a > 1e-6 && b > 1e-6 && target.is_finite();
    if !usable {
        return (Quat::IDENTITY, Quat::IDENTITY);
    }
    let dir = to / dist;
    let d = dist.clamp((a - b).abs() + 1e-5, a + b);
    // The bend plane holds the chain and the pole; fall back to the
    // current bend, then to any perpendicular.
    let side = |v: Vec3| v - dir * v.dot(dir);
    let perp = [
        side(pole - root),
        side(mid - root),
        dir.any_orthonormal_vector(),
    ]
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

/// How far (m) to move a foot so it meets the ground: positive up; ground
/// further than `max` away (a ledge, a cell the foot is crossing onto) is
/// not ground to reach for, so the foot keeps its animated height.
#[must_use]
pub fn foot_offset(ground_y_under_foot: f32, anim_foot_y: f32, max: f32) -> f32 {
    let d = ground_y_under_foot - anim_foot_y;
    if d.is_finite() && d.abs() <= max {
        d
    } else {
        0.0
    }
}

/// Moves `current` toward `target` with time constant `tau` (s), the same
/// at any frame rate, so foot and pelvis corrections glide instead of pop.
#[must_use]
pub fn settle(current: f32, target: f32, dt: f32, tau: f32) -> f32 {
    if tau <= 0.0 || !dt.is_finite() {
        return target;
    }
    target + (current - target) * (-dt.max(0.0) / tau).exp()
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
    if r.is_finite() {
        r.clamp(-0.25, 0.25)
    } else {
        0.0
    }
}

/// An entity's world transform from its own and its ancestors' local
/// transforms (current this frame, unlike `GlobalTransform`, which
/// propagates after animation).
fn world_of(e: Entity, tfs: &Query<&mut Transform>, parents: &Query<&ChildOf>) -> Transform {
    let mut t = tfs.get(e).copied().unwrap_or_default();
    for up in parents.iter_ancestors(e) {
        if let Ok(p) = tfs.get(up) {
            t = *p * t;
        }
    }
    t
}

/// Rotates a bone (and so its children) by `angle` about a world axis.
fn turn(
    bone: Entity,
    axis: Vec3,
    angle: f32,
    tfs: &mut Query<&mut Transform>,
    parents: &Query<&ChildOf>,
) {
    if angle.abs() < 1e-5 {
        return;
    }
    let w = world_of(bone, tfs, parents).rotation;
    if let Ok(mut t) = tfs.get_mut(bone) {
        t.rotation *= Quat::from_axis_angle((w.inverse() * axis).normalize(), angle);
    }
}

/// Sets a bone's world rotation, given its parent's world rotation.
fn set_world_rotation(bone: Entity, parent: Quat, rotation: Quat, tfs: &mut Query<&mut Transform>) {
    if let Ok(mut t) = tfs.get_mut(bone) {
        t.rotation = (parent.inverse() * rotation).normalize();
    }
}

/// Head hidden in first person, the chest following the camera's pitch,
/// the spine leaning into turns.
fn upper_body(
    survivor: &Survivor,
    bones: &HashMap<&'static str, Entity>,
    facing: Quat,
    tfs: &mut Query<&mut Transform>,
    parents: &Query<&ChildOf>,
) {
    let bone = |n: &str| bones.get(n).copied();
    if survivor.headless {
        // Clips key scale too, so this is redone after them every frame.
        for name in ["head", "crest_l", "crest_r"] {
            if let Some(mut t) = bone(name).and_then(|e| tfs.get_mut(e).ok()) {
                t.scale = Vec3::ZERO;
            }
        }
    }
    let (right, forward) = (facing * Vec3::X, facing * Vec3::NEG_Z);
    let (a, b, c) = aim_split(survivor.look_pitch.clamp(-AIM_LIMIT, AIM_LIMIT));
    for (name, angle) in [("spine_02", a), ("spine_03", b), ("head", c)] {
        if let Some(e) = bone(name) {
            turn(e, right, angle, tfs, parents);
        }
    }
    if let Some(e) = bone("spine_01") {
        // Positive yaw rate turns left; leaning left rolls about -forward.
        let angle = -lean(survivor.yaw_rate, survivor.state.speed);
        turn(e, forward, angle, tfs, parents);
    }
}

/// After the clips: the upper body follows the camera's pitch and leans
/// into turns; on the ground, the pelvis drops and the legs bend so both
/// feet meet the voxels under them.
pub fn ik(
    time: Res<Time>,
    world: Res<WorldGen>,
    mut survivors: Query<(Entity, &mut Survivor, &Skeleton)>,
    mut tfs: Query<&mut Transform>,
    parents: Query<&ChildOf>,
) {
    let dt = time.delta_secs();
    for (root, mut survivor, Skeleton(bones)) in &mut survivors {
        let bone = |n: &str| bones.get(n).copied();
        let body = world_of(root, &tfs, &parents);
        upper_body(&survivor, bones, body.rotation, &mut tfs, &parents);
        let forward = body.rotation * Vec3::NEG_Z;

        let s = survivor.state;
        let planted = s.grounded && !s.climbing && !s.mantling && !s.sliding && !s.dead;
        let Some(pelvis) = bone("pelvis") else {
            continue;
        };
        let floor = body.translation.y;
        let mut legs = Vec::with_capacity(2);
        for side in ["l", "r"] {
            let names = [
                format!("thigh_{side}"),
                format!("shin_{side}"),
                format!("ankle_{side}"),
                format!("foot_{side}"),
            ];
            let Some([thigh, shin, ankle, foot]) = names
                .iter()
                .map(|n| bone(n))
                .collect::<Option<Vec<_>>>()
                .and_then(|v| <[Entity; 4]>::try_from(v).ok())
            else {
                continue;
            };
            let at = world_of(foot, &tfs, &parents).translation;
            let ground = ground_below(
                at.x.floor() as i32,
                f64::from(floor) + 0.6,
                at.z.floor() as i32,
                4,
                |x, y, z| world.voxel(x, y, z).is_solid(),
            );
            let target = match ground {
                Some(g) if planted => foot_offset(g as f32, floor, REACH),
                _ => 0.0,
            };
            let i = usize::from(side == "r");
            survivor.feet[i] = settle(survivor.feet[i], target, dt, SETTLE);
            legs.push((
                thigh,
                shin,
                ankle,
                survivor.feet[i],
                world_of(ankle, &tfs, &parents),
            ));
        }
        if legs.iter().all(|l| l.3.abs() < 0.005) {
            continue;
        }
        let drop = legs.iter().map(|l| -l.3).fold(0.0_f32, f32::max).min(REACH);
        if let Some(up) = parents.get(pelvis).ok().map(ChildOf::parent) {
            let p = world_of(up, &tfs, &parents);
            if let Ok(mut t) = tfs.get_mut(pelvis) {
                t.translation += p.rotation.inverse() * (Vec3::NEG_Y * drop) / p.scale.x.max(1e-6);
            }
        }
        for (thigh, shin, ankle, off, ankle_before) in legs {
            let (tw, sw, aw) = (
                world_of(thigh, &tfs, &parents),
                world_of(shin, &tfs, &parents),
                world_of(ankle, &tfs, &parents),
            );
            let target = ankle_before.translation + Vec3::Y * off;
            // Digitigrade knees bend forward: the pole is ahead of the knee.
            let (u, l) = two_bone(
                tw.translation,
                sw.translation,
                aw.translation,
                target,
                sw.translation + forward * 0.5,
            );
            let pelvis_rot = world_of(pelvis, &tfs, &parents).rotation;
            let thigh_rot = u * tw.rotation;
            let shin_rot = l * u * sw.rotation;
            set_world_rotation(thigh, pelvis_rot, thigh_rot, &mut tfs);
            set_world_rotation(shin, thigh_rot, shin_rot, &mut tfs);
            // The foot keeps its pose: only the leg above it bends.
            set_world_rotation(ankle, shin_rot, aw.rotation, &mut tfs);
        }
    }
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
        let (root, mid, end) = (
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.55, 0.05),
            Vec3::new(0.0, 0.1, 0.0),
        );
        for target in [
            Vec3::new(0.0, 0.3, 0.2),
            Vec3::new(0.1, 0.25, -0.1),
            Vec3::new(0.0, 0.2, 0.0),
        ] {
            let r = two_bone(root, mid, end, target, Vec3::new(0.0, 0.5, 1.0));
            let (m, e) = apply(root, mid, end, r);
            assert!((e - target).length() < 1e-3, "{target}: reached {e}");
            assert!(
                ((m - root).length() - (mid - root).length()).abs() < 1e-4,
                "upper keeps its length"
            );
            assert!(
                ((e - m).length() - (end - mid).length()).abs() < 1e-4,
                "lower keeps its length"
            );
        }
    }

    #[test]
    fn ik_unreachable_straightens() {
        let (root, mid, end) = (
            Vec3::ZERO,
            Vec3::new(0.0, -0.5, 0.1),
            Vec3::new(0.0, -1.0, 0.0),
        );
        let target = Vec3::new(3.0, -3.0, 0.0);
        let r = two_bone(root, mid, end, target, Vec3::Z);
        assert!(r.0.is_finite() && r.1.is_finite());
        let (m, e) = apply(root, mid, end, r);
        let dir = target.normalize();
        assert!(
            (m.normalize() - dir).length() < 1e-3,
            "upper points at the target"
        );
        assert!(
            ((e - m).normalize() - dir).length() < 1e-3,
            "lower continues straight"
        );
        // Degenerate input: target on the root.
        let r = two_bone(root, mid, end, root, Vec3::Z);
        assert!(r.0.is_finite() && r.1.is_finite());
    }

    #[test]
    fn ik_bends_toward_pole() {
        let (root, mid, end) = (
            Vec3::ZERO,
            Vec3::new(0.0, -0.5, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
        );
        let target = Vec3::new(0.0, -0.7, 0.0);
        for pole in [Vec3::Z, -Vec3::Z, Vec3::X] {
            let (m, _) = apply(root, mid, end, two_bone(root, mid, end, target, pole));
            assert!(m.dot(pole) > 0.1, "pole {pole}: knee at {m}");
        }
    }

    #[test]
    fn foot_offset_reaches_only_nearby_ground() {
        assert!((foot_offset(0.2, 0.0, 0.35) - 0.2).abs() < 1e-6);
        assert!((foot_offset(-0.1, 0.0, 0.35) + 0.1).abs() < 1e-6);
        assert!(
            foot_offset(1.0, 0.0, 0.35).abs() < 1e-6,
            "a wall step is not ground"
        );
        assert!(
            foot_offset(-1.0, 0.0, 0.35).abs() < 1e-6,
            "a ledge drop is not ground"
        );
        assert!(foot_offset(f32::NAN, 0.0, 0.35).abs() < 1e-6);
    }

    #[test]
    fn corrections_settle_smoothly_at_any_frame_rate() {
        let one = settle(0.0, 1.0, 0.1, 0.1);
        assert!(one > 0.5 && one < 0.7, "{one}");
        let mut many = 0.0;
        for _ in 0..10 {
            many = settle(many, 1.0, 0.01, 0.1);
        }
        assert!(
            (many - one).abs() < 1e-4,
            "same after 10 small steps: {many} vs {one}"
        );
        assert!((settle(0.3, 0.3, 0.016, 0.1) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn aim_split_sums_to_pitch() {
        for p in [-1.2, -0.3, 0.0, 0.5, 1.4] {
            let (a, b, c) = aim_split(p);
            assert!((a + b + c - p).abs() < 1e-6);
            assert!(
                (a - 0.3 * p).abs() < 1e-6
                    && (b - 0.3 * p).abs() < 1e-6
                    && (c - 0.4 * p).abs() < 1e-6
            );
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
