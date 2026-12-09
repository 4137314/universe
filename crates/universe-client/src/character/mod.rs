//! The survivor: the one character everyone plays, built by Blender
//! (`tools/blender/forge`) and animated here.

pub mod clips;
pub mod ik;
pub mod inertia;
pub mod rig;
pub mod spring;

pub use clips::{BodyState, OneShot};
pub use rig::{FullLayer, OneShots, Survivor, SurvivorAssets, SurvivorPlugin, spawn_survivor};

use universe_render::Quality;

/// Which survivor LOD to draw at a distance (m) from the camera.
#[must_use]
pub fn lod_for(quality: Quality, distance: f32) -> usize {
    if distance.is_nan() {
        return 2;
    }
    match quality {
        Quality::Low => 2,
        Quality::Medium => {
            if distance > 20.0 {
                2
            } else {
                1
            }
        }
        Quality::High | Quality::Ultra => {
            if distance > 40.0 {
                2
            } else {
                usize::from(distance > 15.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_for_distance() {
        for d in [0.0, 10.0, 100.0] {
            assert_eq!(lod_for(Quality::Low, d), 2);
        }
        assert_eq!(lod_for(Quality::Medium, 5.0), 1);
        assert_eq!(lod_for(Quality::Medium, 20.0), 1);
        assert_eq!(lod_for(Quality::Medium, 20.5), 2);
        for q in [Quality::High, Quality::Ultra] {
            assert_eq!(lod_for(q, 3.0), 0);
            assert_eq!(lod_for(q, 15.0), 0);
            assert_eq!(lod_for(q, 15.5), 1);
            assert_eq!(lod_for(q, 40.0), 1);
            assert_eq!(lod_for(q, 40.5), 2);
        }
        assert_eq!(
            lod_for(Quality::High, f32::NAN),
            2,
            "unknown distance: cheapest"
        );
    }
}
