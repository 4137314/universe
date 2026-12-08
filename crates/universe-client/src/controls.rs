//! Power-user window controls.
//!
//! | Key | Action                                  |
//! |-----|-----------------------------------------|
//! | F1  | toggle the key help                     |
//! | F3  | toggle the FPS / frame-time overlay     |
//! | F4  | cycle the quality preset at runtime     |
//! | F11 | toggle borderless fullscreen            |
//! | F12 | save a screenshot to `screenshots/`     |

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use universe_render::{InWorld, WorldLoad};

use crate::keymap::{Action, Keymap};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use universe_render::{Quality, WorldGen};

const HELP: &str = "click capture mouse  Esc release  WASD walk  Space jump  Shift sprint\n\
                    LMB mine  RMB place  1-9/wheel slot  E talk  F5 third person  F10 or : settings\n\
                    F1 help  F2 noclip  F3 perf  F4 quality  F11 fullscreen  F12 screenshot";

#[derive(Debug, Default)]
pub struct ControlsPlugin;

#[derive(Component)]
struct HelpText;

/// Timed actions requested on the command line.
#[derive(Resource, Debug, Default)]
pub struct Automation {
    pub screenshot_after: Option<f32>,
    pub exit_after: Option<f32>,
    /// Frame times after the warm-up, reported when `exit_after` fires.
    pub stats: crate::bench::FrameStats,
}

/// Seconds ignored at start-up (shader compilation, first chunk wave).
const WARM_UP: f32 = 3.0;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(WorldLoad, (spawn_help, spawn_hint, spawn_perf))
            .add_systems(
                Update,
                (
                    (toggle_help, toggle_perf, update_perf, cycle_quality).in_set(InWorld),
                    toggle_fullscreen,
                    screenshot,
                    automation,
                ),
            );
    }
}

fn spawn_help(mut commands: Commands, world: Res<WorldGen>) {
    commands.spawn((
        Text::new(format!("{HELP}\nseed {:#x}", world.world.seed.0)),
        // Hidden until F1: the hotbar owns the bottom of the screen.
        Visibility::Hidden,
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            bottom: px(72),
            left: px(8),
            ..default()
        },
        HelpText,
    ));
}

/// Always-visible hint, top right, pointing at the hidden help.
fn spawn_hint(mut commands: Commands) {
    commands.spawn((
        Text::new("F1 help   : settings"),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgba(0.6, 0.7, 0.8, 0.7)),
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            right: px(12),
            ..default()
        },
    ));
}

fn toggle_help(
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    mut help: Single<&mut Visibility, With<HelpText>>,
) {
    if keys.just_pressed(map.key(Action::Help)) {
        help.toggle_visible_hidden();
    }
}

#[derive(Component)]
struct PerfText;

/// One line of the `F3` overlay.
#[must_use]
pub fn perf_line(fps: f64, frame_ms: f64, quality: Quality, pos: Vec3) -> String {
    format!(
        "{fps:>5.0} fps {frame_ms:>6.2} ms  {quality:?}  xyz {:.0} {:.0} {:.0}",
        pos.x, pos.y, pos.z
    )
}

fn spawn_perf(mut commands: Commands) {
    commands.spawn((
        Text::default(),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: px(70),
            left: px(8),
            ..default()
        },
        Visibility::Hidden,
        PerfText,
    ));
}

fn toggle_perf(
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    mut perf: Single<&mut Visibility, With<PerfText>>,
) {
    if keys.just_pressed(map.key(Action::Perf)) {
        perf.toggle_visible_hidden();
    }
}

fn update_perf(
    diagnostics: Res<DiagnosticsStore>,
    quality: Res<Quality>,
    camera: Single<&Transform, With<universe_render::WorldCamera>>,
    mut perf: Single<(&mut Text, &Visibility), With<PerfText>>,
) {
    let (text, visibility) = &mut *perf;
    if **visibility == Visibility::Hidden {
        return;
    }
    let read = |path| {
        diagnostics
            .get(path)
            .and_then(bevy::diagnostic::Diagnostic::smoothed)
            .unwrap_or(0.0)
    };
    text.0 = perf_line(
        read(&FrameTimeDiagnosticsPlugin::FPS),
        read(&FrameTimeDiagnosticsPlugin::FRAME_TIME),
        *quality,
        camera.translation,
    );
}

fn cycle_quality(keys: Res<ButtonInput<KeyCode>>, map: Res<Keymap>, mut quality: ResMut<Quality>) {
    if keys.just_pressed(map.key(Action::Quality)) {
        *quality = quality.next();
        info!("quality preset: {:?}", *quality);
    }
}

fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(map.key(Action::Fullscreen)) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

fn take_screenshot(commands: &mut Commands, time: &Time<Real>) {
    let path = format!(
        "screenshots/universe-{:.0}.png",
        time.elapsed_secs_f64() * 1000.0
    );
    let _ = std::fs::create_dir_all("screenshots");
    info!("screenshot: {path}");
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

fn screenshot(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    time: Res<Time<Real>>,
) {
    if keys.just_pressed(map.key(Action::Screenshot)) {
        take_screenshot(&mut commands, &time);
    }
}

fn automation(
    mut commands: Commands,
    mut auto: ResMut<Automation>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    if auto.screenshot_after.is_some_and(|t| now >= t) {
        auto.screenshot_after = None;
        take_screenshot(&mut commands, &time);
    }
    if auto.exit_after.is_some() && now > WARM_UP {
        auto.stats.push(time.delta_secs());
    }
    if auto.exit_after.is_some_and(|t| now >= t) {
        if let Some(s) = auto.stats.summary() {
            info!(
                "benchmark: {} frames, {:.1} fps avg, p99 {:.2} ms, max {:.2} ms",
                s.frames, s.avg_fps, s.p99_ms, s.max_ms
            );
        }
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_line_is_compact_and_aligned() {
        let line = perf_line(59.94, 16.683, Quality::Low, Vec3::new(10.4, 15.0, -3.6));
        assert_eq!(line, "   60 fps  16.68 ms  Low  xyz 10 15 -4");
    }
}
