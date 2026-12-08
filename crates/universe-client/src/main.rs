//! Universe game client.

mod controls;
mod network;
mod settings;

use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::dev_tools::fps_overlay::{FpsOverlayConfig, FpsOverlayPlugin, FrameTimeGraphConfig};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use clap::Parser;
use universe_core::Seed;
use universe_render::{ChunkStreamingPlugin, PixelCanvasPlugin, WorldCamera, WorldGen};

use settings::{Cli, Settings};

fn main() -> AppExit {
    let cli = Cli::parse();
    let settings = match Settings::resolve(&cli) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("universe: invalid settings: {e}");
            return AppExit::error();
        }
    };
    if cli.save_settings {
        return save_settings(&cli, &settings);
    }

    let window = Window {
        title: format!("Universe {}", env!("CARGO_PKG_VERSION")),
        present_mode: if settings.vsync {
            PresentMode::AutoVsync
        } else {
            PresentMode::AutoNoVsync
        },
        mode: if settings.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        },
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(window),
                ..default()
            })
            .set(ImagePlugin::default_nearest()),
    )
    .add_plugins((
        FreeCameraPlugin,
        FpsOverlayPlugin {
            config: FpsOverlayConfig {
                enabled: false,
                frame_time_graph_config: FrameTimeGraphConfig {
                    enabled: false,
                    ..default()
                },
                ..default()
            },
        },
        PixelCanvasPlugin,
        ChunkStreamingPlugin,
        controls::ControlsPlugin,
    ))
    .insert_resource(settings.quality)
    .insert_resource(WorldGen::new(Seed(settings.seed)))
    .add_systems(Startup, (setup_world, attach_free_camera).chain());

    app.insert_resource(controls::Automation {
        screenshot_after: cli.screenshot_after,
        exit_after: cli.exit_after,
    });
    if settings.online {
        app.add_plugins(network::NetworkPlugin::new(&settings));
    }
    app.run()
}

fn save_settings(cli: &Cli, settings: &Settings) -> AppExit {
    let Some(path) = cli.config.clone().or_else(Settings::default_path) else {
        eprintln!("universe: no settings path (set --config or HOME)");
        return AppExit::error();
    };
    let text = toml::to_string_pretty(settings).expect("settings serialise");
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    match written {
        Ok(()) => {
            println!("{}", path.display());
            AppExit::Success
        }
        Err(e) => {
            eprintln!("universe: {}: {e}", path.display());
            AppExit::error()
        }
    }
}

/// Sun, sky and fog, all tinted by the planet palette.
fn setup_world(
    mut commands: Commands,
    world: Res<WorldGen>,
    quality: Res<universe_render::Quality>,
) {
    let sky = world.palette.ramp(2)[4];
    let sky = Color::linear_rgb(sky[0] * 0.6 + 0.3, sky[1] * 0.6 + 0.35, sky[2] * 0.6 + 0.45);
    commands.insert_resource(ClearColor(sky));
    commands.insert_resource(GlobalAmbientLight {
        brightness: 250.0,
        ..default()
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 4_000.0,
            shadow_maps_enabled: quality.shadows(),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::new(-0.4, -1.0, -0.3), Vec3::Y),
        CascadeShadowConfigBuilder {
            maximum_distance: 160.0,
            ..default()
        }
        .build(),
    ));
}

fn attach_free_camera(
    mut commands: Commands,
    camera: Single<Entity, With<WorldCamera>>,
    world: Res<WorldGen>,
    quality: Res<universe_render::Quality>,
) {
    let sky = world.palette.ramp(2)[4];
    let far = (quality.view_radius() * 32) as f32;
    let ground = world.terrain.height_at(world.seed, 0, 0) as f32;
    commands.entity(*camera).insert((
        Transform::from_xyz(0.0, ground + 14.0, 0.0)
            .looking_to(Vec3::new(1.0, -0.45, 1.0), Vec3::Y),
        FreeCamera::default(),
        DistanceFog {
            color: Color::linear_rgb(sky[0] * 0.6 + 0.3, sky[1] * 0.6 + 0.35, sky[2] * 0.6 + 0.45),
            falloff: FogFalloff::Linear {
                start: far * 0.6,
                end: far,
            },
            ..default()
        },
    ));
}
