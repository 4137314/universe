//! Universe game client.

mod audio;
mod avatar;
mod bench;
mod character;
mod combat;
mod console;
mod controls;
mod crafting;
mod creatures;
mod dialogue;
mod hud;
mod interact;
mod inventory;
mod keymap;
mod knowledge;
mod menu;
mod models;
mod movement;
mod moves;
mod needs;
mod network;
mod peers;
mod player;
mod save;
mod session;
mod settings;
mod settings_ui;
mod ships;
mod vitals;
mod wreck;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use clap::Parser;
use universe_core::Seed;
use universe_render::{
    AtmospherePlugin, ChunkStreamingPlugin, PixelCanvasPlugin, WorldLifecyclePlugin,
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
        WorldLifecyclePlugin,
        PixelCanvasPlugin,
        ChunkStreamingPlugin,
        AtmospherePlugin,
        controls::ControlsPlugin,
        player::PlayerPlugin,
        character::SurvivorPlugin,
        knowledge::KnowledgePlugin {
            sandbox: cli.sandbox,
        },
    ))
    .add_plugins((
        interact::InteractPlugin,
        hud::HudPlugin,
        creatures::CreaturesPlugin,
        avatar::AvatarPlugin,
        session::SessionPlugin,
        crafting::CraftingPlugin,
        dialogue::DialoguePlugin,
        combat::CombatPlugin,
        audio::AudioPlugin,
        needs::NeedsPlugin,
        ships::ShipsPlugin,
        peers::PeersPlugin,
        menu::screen::MenuPlugin,
        network::NetworkPlugin::new(&settings),
        settings_ui::SettingsUiPlugin {
            config: cli.config.clone(),
            open: cli.open_settings,
        },
    ))
    .insert_resource(avatar::ThirdPerson(cli.third_person))
    .insert_resource(settings.quality)
    .insert_resource(keymap_from(&settings))
    .insert_resource(settings.clone());
    if cli.skips_menu() {
        let (name, seed, dir) = direct_start(&cli, &settings);
        let online = settings.online;
        app.add_systems(Startup, move |mut commands: Commands| {
            session::begin(&mut commands, &name, seed, dir.clone(), online);
        });
    } else {
        let root = save::worlds_dir().unwrap_or_else(|| "worlds".into());
        let worlds = save::list(&root);
        app.insert_resource(menu::screen::MenuState(menu::Menu::new(
            &root,
            worlds,
            fresh_seed(),
            settings.online,
        )));
    }

    if let Some(at) = cli.at {
        app.insert_resource(player::SpawnAt(at));
    }
    app.insert_resource(controls::Automation {
        screenshot_after: cli.screenshot_after,
        exit_after: cli.exit_after,
        stats: bench::FrameStats::default(),
    });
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

/// The controls from `settings.toml`, warning about entries that make no sense.
fn keymap_from(settings: &settings::Settings) -> keymap::Keymap {
    let (map, errors) = keymap::Keymap::from_names(&settings.keys);
    for e in errors {
        warn!("settings [keys]: {e}");
    }
    map
}

/// The world to play without the menu: `--world NAME` is a saved world (made
/// if missing, from the configured seed); otherwise a throwaway seeded world.
fn direct_start(cli: &Cli, settings: &Settings) -> (String, u64, Option<std::path::PathBuf>) {
    match &cli.world {
        Some(name) => {
            let dir = save::worlds_dir().map(|root| root.join(save::slug(name)));
            (name.clone(), settings.seed, dir)
        }
        None => (format!("seed {:x}", settings.seed), settings.seed, None),
    }
}

/// A seed for a new world, from the clock.
fn fresh_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    Seed(nanos as u64).derive("new world").0
}
