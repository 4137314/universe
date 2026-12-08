//! Universe game client.

mod controls;
mod network;
mod settings;

use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraPlugin};
use bevy::dev_tools::fps_overlay::{FpsOverlayConfig, FpsOverlayPlugin, FrameTimeGraphConfig};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use clap::Parser;
use universe_core::Seed;
use universe_render::{
    AtmospherePlugin, ChunkStreamingPlugin, PixelCanvasPlugin, WorldCamera, WorldGen,
};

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
        AtmospherePlugin,
        controls::ControlsPlugin,
    ))
    .insert_resource(settings.quality)
    .insert_resource(WorldGen::new(Seed(settings.seed)))
    .add_systems(Startup, attach_free_camera);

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

fn attach_free_camera(
    mut commands: Commands,
    camera: Single<Entity, With<WorldCamera>>,
    world: Res<WorldGen>,
) {
    let ground = world.world.surface_at(0, 0) as f32;
    commands.entity(*camera).insert((
        Transform::from_xyz(0.0, ground + 14.0, 0.0)
            .looking_to(Vec3::new(1.0, -0.45, 1.0), Vec3::Y),
        FreeCamera::default(),
    ));
}
