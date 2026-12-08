//! Night-time cyberpunk atmosphere: HDR camera, moonlight, fog, and the
//! post-processing each quality preset can afford.

use bevy::camera::Hdr;
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use crate::chunks::WorldGen;
use crate::pixel::WorldCamera;
use crate::quality::Quality;

/// Sky, light, fog and per-preset post-processing.
#[derive(Debug, Default)]
pub struct AtmospherePlugin;

#[derive(Component)]
struct Moon;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(PostStartup, setup_camera)
            .add_systems(Update, apply_quality);
    }
}

/// Night sky: the darkest palette shade pushed towards deep blue.
fn sky(world: &WorldGen) -> Color {
    let c = world.palette.ramp(2)[0];
    Color::linear_rgb(
        c[0] * 0.15 + 0.004,
        c[1] * 0.15 + 0.005,
        c[2] * 0.15 + 0.014,
    )
}

/// Fog: city light scattered in haze, a purple-magenta glow.
fn haze(world: &WorldGen) -> Color {
    let c = world.palette.ramp(3)[1];
    Color::linear_rgb(c[0] * 0.08 + 0.025, c[1] * 0.05 + 0.012, c[2] * 0.08 + 0.04)
}

fn setup(mut commands: Commands, world: Res<WorldGen>, quality: Res<Quality>) {
    commands.insert_resource(ClearColor(sky(&world)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.55, 0.6, 1.0),
        brightness: 120.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(0.65, 0.75, 1.0),
            illuminance: 1_200.0,
            shadow_maps_enabled: quality.shadows(),
            ..default()
        },
        Transform::default().looking_to(Vec3::new(-0.5, -1.0, -0.25), Vec3::Y),
        CascadeShadowConfigBuilder {
            maximum_distance: 140.0,
            ..default()
        }
        .build(),
        Moon,
    ));
}

fn setup_camera(
    mut commands: Commands,
    camera: Single<Entity, With<WorldCamera>>,
    world: Res<WorldGen>,
    quality: Res<Quality>,
) {
    let far = (quality.view_radius() * 32) as f32;
    commands.entity(*camera).insert((
        Hdr,
        Tonemapping::TonyMcMapface,
        DistanceFog {
            color: haze(&world),
            falloff: FogFalloff::Linear {
                start: far * 0.35,
                end: far,
            },
            ..default()
        },
    ));
}

/// Adds or removes the costly effects whenever the preset changes.
fn apply_quality(
    mut commands: Commands,
    quality: Res<Quality>,
    camera: Single<Entity, With<WorldCamera>>,
    mut moon: Single<&mut DirectionalLight, With<Moon>>,
    mut fog: Single<&mut DistanceFog, With<WorldCamera>>,
) {
    if !quality.is_changed() {
        return;
    }
    let mut cam = commands.entity(*camera);
    if quality.bloom() {
        cam.insert(Bloom::NATURAL);
    } else {
        cam.remove::<Bloom>();
    }
    if quality.ssao() {
        cam.insert(ScreenSpaceAmbientOcclusion::default());
    } else {
        // SSAO pulls in depth and normal prepasses; drop them too, or cheaper
        // presets keep paying for two extra geometry passes.
        cam.remove::<(ScreenSpaceAmbientOcclusion, DepthPrepass, NormalPrepass)>();
    }
    moon.shadow_maps_enabled = quality.shadows();
    let far = (quality.view_radius() * 32) as f32;
    fog.falloff = FogFalloff::Linear {
        start: far * 0.35,
        end: far,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_ssao_presets_drops_its_prepasses() {
        let mut app = App::new();
        app.add_systems(Update, apply_quality)
            .insert_resource(Quality::Ultra);
        let camera = app
            .world_mut()
            .spawn((WorldCamera, DistanceFog::default()))
            .id();
        app.world_mut().spawn((DirectionalLight::default(), Moon));

        app.update();
        assert!(app.world().entity(camera).contains::<DepthPrepass>());

        *app.world_mut().resource_mut::<Quality>() = Quality::Low;
        app.update();
        let cam = app.world().entity(camera);
        assert!(!cam.contains::<ScreenSpaceAmbientOcclusion>());
        assert!(!cam.contains::<DepthPrepass>() && !cam.contains::<NormalPrepass>());
        assert!(!cam.contains::<Bloom>());
    }
}
