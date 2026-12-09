//! The settings console on screen: `F10` opens it, `:` opens it on the
//! command line. Keys are handled by [`crate::console::Console`].

use std::path::PathBuf;

use bevy::camera::Projection;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key as LogicalKey, KeyboardInput};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, MonitorSelection, PresentMode, WindowMode};
use universe_render::InWorld;
use universe_render::{Quality, WorldCamera};

use crate::console::{Action, Console, Entry, Key, Mode, Value};
use crate::keymap::{self, Keymap};
use crate::settings::{AcrobaticCamera, Settings};

/// Present while the console is open; gameplay input pauses.
#[derive(Resource, Debug)]
pub struct ConsoleOpen;

#[derive(Debug, Default)]
pub struct SettingsUiPlugin {
    /// `--config` path, where `:w` saves.
    pub config: Option<PathBuf>,
    /// Open the console at start-up.
    pub open: bool,
}

#[derive(Resource, Debug, Clone)]
struct ConfigPath(Option<PathBuf>);

#[derive(Resource, Debug)]
struct ConsoleState(Console);

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct Line(usize);

#[derive(Component)]
struct StatusLine;

const QUALITY: &[&str] = &["low", "medium", "high", "ultra"];
const ACROBATIC: &[&str] = &["full", "reduced", "off"];
const ACROBATIC_MODES: [AcrobaticCamera; 3] = [
    AcrobaticCamera::Full,
    AcrobaticCamera::Reduced,
    AcrobaticCamera::Off,
];
const PRESETS: [Quality; 4] = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];
const CYAN: Color = Color::srgb(0.3, 1.0, 1.0);
const MAGENTA: Color = Color::srgb(1.0, 0.3, 0.85);
const DIM: Color = Color::srgb(0.55, 0.6, 0.7);

impl Plugin for SettingsUiPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ConfigPath(self.config.clone()))
            .add_systems(Startup, spawn_panel)
            .add_systems(PostStartup, apply_all)
            .add_systems(
                PostStartup,
                open_at_start.run_if({
                    let open = self.open;
                    move || open
                }),
            )
            .add_systems(
                Update,
                (open_console.in_set(InWorld), console_keys, draw).chain(),
            );
    }
}

fn entries(s: &Settings, quality: Quality) -> Vec<Entry> {
    let number = |value, min, max, step| Value::Number {
        value,
        min,
        max,
        step,
    };
    vec![
        Entry {
            key: "quality",
            help: "render preset: canvas size, view distance, effects",
            value: Value::Choice {
                index: PRESETS.iter().position(|&q| q == quality).unwrap_or(0),
                options: QUALITY,
            },
        },
        Entry {
            key: "fov",
            help: "vertical field of view, degrees",
            value: number(s.fov, 50.0, 110.0, 5.0),
        },
        Entry {
            key: "sensitivity",
            help: "mouse look multiplier",
            value: number(s.sensitivity, 0.1, 3.0, 0.1),
        },
        Entry {
            key: "volume",
            help: "master volume",
            value: number(s.volume, 0.0, 1.0, 0.1),
        },
        Entry {
            key: "vsync",
            help: "vertical sync (off: uncapped, for benchmarks)",
            value: Value::Bool(s.vsync),
        },
        Entry {
            key: "fullscreen",
            help: "borderless fullscreen",
            value: Value::Bool(s.fullscreen),
        },
        Entry {
            key: "perf",
            help: "frame-time overlay (F3)",
            value: Value::Bool(s.perf),
        },
        Entry {
            key: "acrobatic camera",
            help: "first-person view turning with flips and rolls",
            value: Value::Choice {
                index: ACROBATIC_MODES
                    .iter()
                    .position(|&m| m == s.acrobatic_camera)
                    .unwrap_or(0),
                options: ACROBATIC,
            },
        },
    ]
}

/// Copies console values back into the settings.
fn store(console: &Console, s: &mut Settings, quality: &mut Quality) {
    for e in &console.entries {
        match (e.key, &e.value) {
            ("quality", Value::Choice { index, .. }) => *quality = PRESETS[*index],
            ("fov", Value::Number { value, .. }) => s.fov = *value,
            ("sensitivity", Value::Number { value, .. }) => s.sensitivity = *value,
            ("volume", Value::Number { value, .. }) => s.volume = *value,
            ("vsync", Value::Bool(b)) => s.vsync = *b,
            ("fullscreen", Value::Bool(b)) => s.fullscreen = *b,
            ("perf", Value::Bool(b)) => s.perf = *b,
            ("acrobatic camera", Value::Choice { index, .. }) => {
                s.acrobatic_camera = ACROBATIC_MODES[*index];
            }
            _ => {}
        }
    }
    s.quality = *quality;
}

fn spawn_panel(mut commands: Commands, settings: Res<Settings>, quality: Res<Quality>) {
    let lines = entries(&settings, *quality).len();
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(20),
                right: percent(20),
                top: percent(15),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(12)),
                row_gap: px(4),
                border: UiRect::all(px(1)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.92)),
            BorderColor::all(CYAN),
            Visibility::Hidden,
            GlobalZIndex(10),
            Panel,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new(
                    "UNIVERSE :: settings    j/k move  h/l change  / search  :w save  :q close",
                ),
                font(14.0),
                TextColor(MAGENTA),
            ));
            for i in 0..lines {
                panel.spawn((Text::default(), font(16.0), TextColor(DIM), Line(i)));
            }
            panel.spawn((Text::default(), font(15.0), TextColor(CYAN), StatusLine));
        });
}

fn open_console(
    mut commands: Commands,
    mut events: MessageReader<KeyboardInput>,
    state: Option<Res<ConsoleState>>,
    settings: Res<Settings>,
    quality: Res<Quality>,
    map: Res<Keymap>,
    mut cursor: Single<&mut CursorOptions>,
) {
    if state.is_some() {
        return;
    }
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let colon = matches!(&ev.logical_key, LogicalKey::Character(c) if c.as_str() == ":");
        if ev.key_code == map.key(keymap::Action::Settings) || colon {
            // The `:` itself reaches `console_keys` this frame and opens the
            // command line there.
            let console = Console::new(entries(&settings, *quality));
            commands.insert_resource(ConsoleState(console));
            commands.insert_resource(ConsoleOpen);
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
            return;
        }
    }
}

fn open_at_start(mut commands: Commands, settings: Res<Settings>, quality: Res<Quality>) {
    let mut console = Console::new(entries(&settings, *quality));
    for c in "jl/sens".chars() {
        console.key(Key::Char(c));
    }
    commands.insert_resource(ConsoleState(console));
    commands.insert_resource(ConsoleOpen);
}

fn decode(ev: &KeyboardInput) -> Option<Key> {
    Some(match &ev.logical_key {
        LogicalKey::Enter => Key::Enter,
        LogicalKey::Escape => Key::Esc,
        LogicalKey::Backspace => Key::Backspace,
        LogicalKey::ArrowUp => Key::Up,
        LogicalKey::ArrowDown => Key::Down,
        LogicalKey::ArrowLeft => Key::Left,
        LogicalKey::ArrowRight => Key::Right,
        LogicalKey::Space => Key::Char(' '),
        LogicalKey::Character(c) => Key::Char(c.chars().next()?),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn console_keys(
    mut commands: Commands,
    mut events: MessageReader<KeyboardInput>,
    state: Option<ResMut<ConsoleState>>,
    mut settings: ResMut<Settings>,
    mut quality: ResMut<Quality>,
    config: Res<ConfigPath>,
    window: Single<&mut Window>,
    camera: Single<&mut Projection, With<WorldCamera>>,
    mut keys: ResMut<Keymap>,
) {
    let Some(mut state) = state else {
        return;
    };
    let (mut window, mut projection) = (window, camera);
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let Some(key) = decode(ev) else { continue };
        for action in state.0.key(key) {
            match action {
                Action::Changed(_) => {
                    store(&state.0, &mut settings, &mut quality);
                    apply(&settings, &mut window, &mut projection);
                }
                Action::Save => {
                    state.0.message = match settings.save(config.0.clone()) {
                        Ok(path) => format!("\"{}\" written", path.display()),
                        Err(e) => format!("E212: Can't open file for writing: {e}"),
                    };
                }
                Action::Map(action, key) => {
                    state.0.message = rebind(&mut keys, &action, &key);
                    settings.keys = keys.to_names();
                }
                Action::Close => {
                    commands.remove_resource::<ConsoleState>();
                    commands.remove_resource::<ConsoleOpen>();
                    return;
                }
            }
        }
    }
}

/// Applies `:map <action> <key>` and describes the result for the status line.
fn rebind(keys: &mut Keymap, action: &str, key: &str) -> String {
    let Some(a) = keymap::Action::from_name(action) else {
        let names: Vec<_> = keymap::Action::ALL.iter().map(|a| a.name()).collect();
        return format!("E474: unknown action {action} (one of {})", names.join(" "));
    };
    let Some(k) = keymap::parse_key(key) else {
        return format!("E474: unknown key {key}");
    };
    let name = keymap::key_name(k);
    match keys.bind(a, k) {
        Some(other) => format!(
            "{action} -> {name}; {} -> {} (swapped)",
            other.name(),
            keymap::key_name(keys.key(other))
        ),
        None => format!("{action} -> {name}  (:w to keep)"),
    }
}

fn apply(settings: &Settings, window: &mut Window, projection: &mut Projection) {
    window.present_mode = if settings.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    window.mode = if settings.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    if let Projection::Perspective(p) = projection {
        p.fov = settings.fov.to_radians();
    }
}

fn apply_all(
    settings: Res<Settings>,
    mut window: Single<&mut Window>,
    mut projection: Single<&mut Projection, With<WorldCamera>>,
) {
    apply(&settings, &mut window, &mut projection);
}

fn draw(
    state: Option<Res<ConsoleState>>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor), Without<StatusLine>>,
    mut status: Single<&mut Text, With<StatusLine>>,
) {
    let Some(state) = state else {
        **panel = Visibility::Hidden;
        return;
    };
    **panel = Visibility::Visible;
    if !state.is_changed() {
        return;
    }
    let c = &state.0;
    for (line, mut text, mut color) in &mut lines {
        let Some(e) = c.entries.get(line.0) else {
            continue;
        };
        let here = line.0 == c.cursor;
        text.0 = format!(
            "{} {:>2} {:<12} {:<8} {}",
            if here { ">" } else { " " },
            line.0 + 1,
            e.key,
            e.value.show(),
            e.help
        );
        color.0 = if here { CYAN } else { DIM };
    }
    status.0 = match &c.mode {
        Mode::Normal if c.message.is_empty() => "-- NORMAL --".to_owned(),
        Mode::Normal => c.message.clone(),
        Mode::Command(s) => format!(":{s}"),
        Mode::Search(s) => format!("/{s}"),
    };
}
