//! Inertial transitions: when the shown clip changes, each bone keeps the
//! difference between where it was and where the new clip puts it, and that
//! difference fades out, so poses flow instead of popping.

use bevy::prelude::*;

use super::ik::Skeleton;
use super::rig::{FullLayer, Survivor};

/// Below this the old pose is gone; stop tracking it.
const DONE: f32 = 6.0;

/// The fading difference between a survivor's old pose and its new clip.
#[derive(Component, Debug, Default)]
pub struct Inertia {
    /// Per bone: rotation and translation still to fade out.
    offsets: Vec<(Entity, Quat, Vec3)>,
    /// The pose at the switch, until the new clip's first frame is known.
    prev: Vec<(Entity, Quat, Vec3)>,
    age: f32,
    half_life: f32,
}

/// Records the pose a survivor is leaving (its bones still hold last
/// frame's pose). Distant peers (LOD 2) skip this; the local survivor never
/// does.
pub fn capture_inertia(
    mut survivors: Query<(&mut Survivor, &Skeleton, &mut Inertia, Has<FullLayer>)>,
    tfs: Query<&Transform>,
) {
    for (mut survivor, Skeleton(bones), mut inertia, local) in &mut survivors {
        let Some(half_life) = survivor.transition.take() else {
            continue;
        };
        if survivor.lod >= 2 && !local {
            continue;
        }
        inertia.prev = bones
            .values()
            .filter_map(|&e| tfs.get(e).ok().map(|t| (e, t.rotation, t.translation)))
            .collect();
        inertia.half_life = half_life;
    }
}

/// After the clips are sampled: turns a fresh switch into offsets, then
/// lays the fading offsets over the animated pose.
pub fn apply_inertia(
    time: Res<Time>,
    mut survivors: Query<&mut Inertia>,
    mut tfs: Query<&mut Transform>,
) {
    let dt = time.delta_secs();
    for mut inertia in &mut survivors {
        if !inertia.prev.is_empty() {
            let prev = std::mem::take(&mut inertia.prev);
            inertia.offsets = prev
                .into_iter()
                .filter_map(|(e, r, t)| {
                    let now = tfs.get(e).ok()?;
                    Some((e, r * now.rotation.inverse(), t - now.translation))
                })
                .collect();
            inertia.age = 0.0;
        } else if !inertia.offsets.is_empty() {
            inertia.age += dt;
        }
        if inertia.age > DONE * inertia.half_life {
            inertia.offsets.clear();
        }
        let (age, half_life) = (inertia.age, inertia.half_life);
        let k = 0.5f32.powf(age / half_life.max(1e-4));
        for &(e, rot, shift) in &inertia.offsets {
            if let Ok(mut tf) = tfs.get_mut(e) {
                tf.rotation = (decay(rot, half_life, age) * tf.rotation).normalize();
                tf.translation += shift * k;
            }
        }
    }
}

/// `offset` faded by `age` seconds with the given half-life.
#[must_use]
pub fn decay(offset: Quat, half_life: f32, age: f32) -> Quat {
    let k = 0.5f32.powf(age / half_life.max(1e-4));
    Quat::IDENTITY.slerp(offset, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decay_halves_at_half_life() {
        let offset = Quat::from_rotation_x(1.0);
        let half = decay(offset, 0.1, 0.1);
        assert!((half.to_axis_angle().1 - 0.5).abs() < 1e-3, "{half:?}");
        assert!((decay(offset, 0.1, 0.0).to_axis_angle().1 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn decay_reaches_identity() {
        let offset = Quat::from_rotation_y(2.0);
        assert!(decay(offset, 0.1, 2.0).angle_between(Quat::IDENTITY) < 1e-3);
    }
}
