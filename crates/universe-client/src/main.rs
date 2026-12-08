//! Universe game client.

mod avatar;
mod bench;
mod console;
mod controls;
mod creatures;
mod hud;
mod interact;
mod inventory;
mod models;
mod movement;
mod network;
mod player;
mod settings;
mod settings_ui;
mod vitals;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use clap::Parser;
use universe_core::Seed;
use universe_render::{AtmospherePlugin, ChunkStreamingPlugin, PixelCanvasPlugin, WorldGen};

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
    let mut window = window;
    if let Some([w, h]) = settings.window {
        window.resolution = (w, h).into();
    }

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
        FrameTimeDiagnosticsPlugin::default(),
        PixelCanvasPlugin,
        ChunkStreamingPlugin,
        AtmospherePlugin,
        controls::ControlsPlugin,
        player::PlayerPlugin,
    ))
    .add_plugins((
        interact::InteractPlugin,
        hud::HudPlugin,
        creatures::CreaturesPlugin,
        avatar::AvatarPlugin,
        settings_ui::SettingsUiPlugin {
            config: cli.config.clone(),
            open: cli.open_settings,
        },
    ))
    .insert_resource(avatar::ThirdPerson(cli.third_person))
    .insert_resource(settings.quality)
    .insert_resource(settings.clone())
    .insert_resource(WorldGen::new(Seed(settings.seed)));

    app.insert_resource(controls::Automation {
        screenshot_after: cli.screenshot_after,
        exit_after: cli.exit_after,
        stats: bench::FrameStats::default(),
    });
    if settings.online {
        app.add_plugins(network::NetworkPlugin::new(&settings));
    }
    app.run()
}

fn save_settings(cli: &Cli, settings: &Settings) -> AppExit {
    match settings.save(cli.config.clone()) {
        Ok(path) => {
            println!("{}", path.display());
            AppExit::Success
        }
        Err(e) => {
            eprintln!("universe: {e}");
            AppExit::error()
        }
    }
}
