//! First-person player: walks, sprints and jumps under gravity, collides with
//! the voxel world. `F2` toggles a debug noclip flight.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::physics::{Body, overlaps, spawn_point, step};
use universe_render::{WorldCamera, WorldGen};

const HALF: [f32; 3] = [0.3, 0.9, 0.3];
/// Eye height above the body centre.
const EYE: f32 = 0.7;
const GRAVITY: f32 = 24.0;
const WALK: f32 = 4.5;
const SPRINT: f32 = 8.0;
const JUMP: f32 = 8.0;
/// Debug noclip speed (sprint multiplies it by 4).
const FLY: f32 = 12.0;
/// Radians per pixel of mouse motion.
const SENSITIVITY: f32 = 0.002;
const PITCH_LIMIT: f32 = 1.5;
/// Longest frame the simulation accepts; physics sub-steps inside it.
const MAX_DT: f32 = 0.1;
/// How far to look for a street to spawn on.
const SPAWN_SEARCH: i32 = 2048;

/// The player's simulated body and view angles, on the world camera.
#[derive(Component, Debug)]
pub struct Player {
    pub body: Body,
    pub yaw: f32,
    pub pitch: f32,
    /// Debug flight through walls (`F2`).
    pub noclip: bool,
}

/// Movement keys held this frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoveInput {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
}

/// Unit horizontal direction for the held keys at a given yaw (zero if none).
#[must_use]
pub fn wish_direction(yaw: f32, input: MoveInput) -> Vec3 {
    let rotation = Quat::from_rotation_y(yaw);
    let (forward, right) = (rotation * Vec3::NEG_Z, rotation * Vec3::X);
    let axis = |pos: bool, neg: bool| f32::from(u8::from(pos)) - f32::from(u8::from(neg));
    (forward * axis(input.forward, input.back) + right * axis(input.right, input.left))
        .normalize_or_zero()
}

#[derive(Debug, Default)]
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, spawn)
            .add_systems(Update, (grab_cursor, toggle_noclip, (look, walk).chain()));
    }
}

fn spawn(mut commands: Commands, camera: Single<Entity, With<WorldCamera>>, world: Res<WorldGen>) {
    let w = &world.world;
    let (x, z) = w.street_near(0, 0, SPAWN_SEARCH).unwrap_or((0, 0));
    let player = Player {
        body: Body {
            pos: spawn_point(w, x, z, HALF[1]),
            vel: [0.0; 3],
            half: HALF,
            grounded: false,
        },
        yaw: 0.0,
        pitch: 0.0,
        noclip: false,
    };
    commands
        .entity(*camera)
        .insert((Transform::from_translation(eye(&player.body)), player));
}

fn eye(body: &Body) -> Vec3 {
    Vec3::new(
        body.pos[0] as f32,
        body.pos[1] as f32 + EYE,
        body.pos[2] as f32,
    )
}

fn grab_cursor(
    mut cursor: Single<&mut CursorOptions>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if mouse.just_pressed(MouseButton::Left) {
        cursor.visible = false;
        cursor.grab_mode = CursorGrabMode::Locked;
    }
    if keys.just_pressed(KeyCode::Escape) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions>,
    mut player: Single<&mut Player>,
) {
    if cursor.grab_mode == CursorGrabMode::None {
        return;
    }
    player.yaw -= motion.delta.x * SENSITIVITY;
    player.pitch = (player.pitch - motion.delta.y * SENSITIVITY).clamp(-PITCH_LIMIT, PITCH_LIMIT);
}

fn walk(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldGen>,
    mut query: Single<(&mut Player, &mut Transform)>,
) {
    let (player, transform) = &mut *query;
    let input = MoveInput {
        forward: keys.pressed(KeyCode::KeyW),
        back: keys.pressed(KeyCode::KeyS),
        left: keys.pressed(KeyCode::KeyA),
        right: keys.pressed(KeyCode::KeyD),
    };
    let sprint = keys.pressed(KeyCode::ShiftLeft);
    let dt = time.delta_secs().min(MAX_DT);
    let wish = wish_direction(player.yaw, input);
    let noclip = player.noclip;
    let body = &mut player.body;
    if noclip {
        let vertical = f32::from(u8::from(keys.pressed(KeyCode::Space)))
            - f32::from(u8::from(keys.pressed(KeyCode::ControlLeft)));
        let speed = if sprint { FLY * 4.0 } else { FLY };
        let v = (wish + Vec3::Y * vertical) * speed * dt;
        body.vel = [0.0; 3];
        for (p, d) in body.pos.iter_mut().zip([v.x, v.y, v.z]) {
            *p += f64::from(d);
        }
    } else {
        let speed = if sprint { SPRINT } else { WALK };
        body.vel[0] = wish.x * speed;
        body.vel[2] = wish.z * speed;
        if body.grounded && keys.pressed(KeyCode::Space) {
            body.vel[1] = JUMP;
        }
        let w = &world.world;
        step(body, dt, GRAVITY, |x, y, z| w.voxel_at(x, y, z).is_solid());
    }
    transform.translation = eye(body);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}

/// `F2`: noclip on/off. Landing inside solid voxels moves the body to the
/// surface of its column instead of letting collision push it out.
fn toggle_noclip(
    keys: Res<ButtonInput<KeyCode>>,
    world: Res<WorldGen>,
    mut player: Single<&mut Player>,
) {
    if !keys.just_pressed(KeyCode::F2) {
        return;
    }
    player.noclip = !player.noclip;
    if !player.noclip {
        let w = &world.world;
        if overlaps(&player.body, |x, y, z| w.voxel_at(x, y, z).is_solid()) {
            let [x, _, z] = player.body.pos.map(|p| p.floor() as i32);
            player.body.pos = spawn_point(w, x, z, HALF[1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FWD: MoveInput = MoveInput {
        forward: true,
        back: false,
        left: false,
        right: false,
    };

    #[test]
    fn forward_follows_yaw() {
        assert!(wish_direction(0.0, FWD).abs_diff_eq(Vec3::NEG_Z, 1e-6));
        let turned = wish_direction(std::f32::consts::FRAC_PI_2, FWD);
        assert!(turned.abs_diff_eq(Vec3::NEG_X, 1e-6), "{turned}");
    }

    #[test]
    fn diagonals_are_not_faster() {
        let d = wish_direction(0.3, MoveInput { right: true, ..FWD });
        assert!((d.length() - 1.0).abs() < 1e-6);
        assert_eq!(
            wish_direction(0.0, MoveInput { back: true, ..FWD }),
            Vec3::ZERO
        );
    }
}
