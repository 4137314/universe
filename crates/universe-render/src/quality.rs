//! Quality presets, from integrated laptop GPUs to modern gaming cards.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Rendering preset. Chosen at start-up and switchable at runtime.
#[derive(
    Resource, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Integrated GPUs (e.g. Intel UHD 620): small canvas, no shadows.
    Low,
    #[default]
    Medium,
    High,
    /// Modern discrete GPUs: large canvas, long view distance.
    Ultra,
}

impl Quality {
    /// Target vertical resolution of the pixel canvas. The real canvas height is
    /// the window height divided by the integer upscale nearest to this target.
    #[must_use]
    pub fn canvas_height(self) -> u32 {
        match self {
            Quality::Low => 180,
            Quality::Medium => 270,
            // Native resolution: the pixel-art filter is off.
            Quality::High | Quality::Ultra => u32::MAX,
        }
    }

    /// Horizontal chunk radius kept loaded around the camera.
    #[must_use]
    pub fn view_radius(self) -> i32 {
        match self {
            Quality::Low => 3,
            Quality::Medium => 5,
            Quality::High => 7,
            Quality::Ultra => 10,
        }
    }

    /// Smooth surface-nets terrain and native resolution instead of
    /// pixel-art cubes.
    #[must_use]
    pub fn smooth_terrain(self) -> bool {
        matches!(self, Quality::High | Quality::Ultra)
    }

    #[must_use]
    pub fn shadows(self) -> bool {
        !matches!(self, Quality::Low)
    }

    /// Bloom on emissive neon (an extra full-screen pass chain).
    #[must_use]
    pub fn bloom(self) -> bool {
        !matches!(self, Quality::Low)
    }

    /// Screen-space ambient occlusion (needs depth/normal prepasses).
    #[must_use]
    pub fn ssao(self) -> bool {
        matches!(self, Quality::High | Quality::Ultra)
    }

    /// Chunk generation jobs started per frame, to avoid frame spikes.
    #[must_use]
    pub fn chunk_jobs_per_frame(self) -> usize {
        match self {
            Quality::Low => 2,
            Quality::Medium => 4,
            Quality::High => 6,
            Quality::Ultra => 8,
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Quality::Low => Quality::Medium,
            Quality::Medium => Quality::High,
            Quality::High => Quality::Ultra,
            Quality::Ultra => Quality::Low,
        }
    }
}

/// Integer upscale factor for a window height, never below 1.
#[must_use]
pub fn upscale_for(window_height: u32, target_canvas_height: u32) -> u32 {
    (f64::from(window_height) / f64::from(target_canvas_height.max(1)))
        .round()
        .max(1.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale_is_integer_and_at_least_one() {
        assert_eq!(upscale_for(1080, 270), 4);
        assert_eq!(upscale_for(768, 180), 4);
        assert_eq!(upscale_for(100, 540), 1);
        assert_eq!(upscale_for(2160, 540), 4);
    }

    #[test]
    fn low_preset_is_cheap() {
        assert!(!Quality::Low.bloom() && !Quality::Low.ssao() && !Quality::Low.shadows());
        assert!(Quality::Medium.bloom() && !Quality::Medium.ssao());
        assert!(Quality::Ultra.ssao() && Quality::Ultra.bloom());
    }

    #[test]
    fn high_presets_go_modern_low_ones_stay_retro() {
        assert!(!Quality::Low.smooth_terrain() && !Quality::Medium.smooth_terrain());
        assert!(Quality::High.smooth_terrain() && Quality::Ultra.smooth_terrain());
        // Modern presets render at the window's own resolution.
        assert_eq!(upscale_for(2160, Quality::High.canvas_height()), 1);
        assert_eq!(upscale_for(720, Quality::Low.canvas_height()), 4);
    }

    #[test]
    fn presets_cycle() {
        let mut q = Quality::Low;
        for _ in 0..4 {
            q = q.next();
        }
        assert_eq!(q, Quality::Low);
    }
}
