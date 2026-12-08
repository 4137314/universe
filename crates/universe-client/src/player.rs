//! First-person player: walks, sprints and jumps under gravity, collides with
//! the voxel world. `F2` swaps to a debug free camera and back.

use bevy::camera_controller::free_camera::FreeCamera;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::physics::{Body, spawn_point, step};
use universe_render::{WorldCamera, WorldGen};

const HALF: [f32; 3] = [0.3, 0.9, 0.3];
/// Eye height above the body centre.
const EYE: f32 = 0.7;
const GRAVITY: f32 = 24.0;
const WALK: f32 = 4.5;
const SPRINT: f32 = 8.0;
const JUMP: f32 = 8.0;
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
}

#[derive(Debug, Default)]
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, spawn).add_systems(
            Update,
            (grab_cursor, toggle_debug_fly, (look, walk).chain()),
        );
    }
}

fn spawn(mut commands: Commands, camera: Single<Entity, With<WorldCamera>>, world: Res<WorldGen>) {
    let w = &world.world;
    let (x, z) = w.street_near(0, 0, SPAWN_SEARCH).unwrap_or((0, 0));
    let pos = spawn_point(w, x, z, HALF[1]);
    let player = Player {
        body: Body {
            pos,
            vel: [0.0; 3],
            half: HALF,
            grounded: false,
        },
        yaw: 0.0,
        pitch: 0.0,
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
    mut player: Single<&mut Player, Without<FreeCamera>>,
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
    mut query: Single<(&mut Player, &mut Transform), Without<FreeCamera>>,
) {
    let (player, transform) = &mut *query;
    let rotation = Quat::from_rotation_y(player.yaw);
    let (forward, right) = (rotation * Vec3::NEG_Z, rotation * Vec3::X);
    let mut wish = Vec3::ZERO;
    for (key, dir) in [
        (KeyCode::KeyW, forward),
        (KeyCode::KeyS, -forward),
        (KeyCode::KeyD, right),
        (KeyCode::KeyA, -right),
    ] {
        if keys.pressed(key) {
            wish += dir;
        }
    }
    let speed = if keys.pressed(KeyCode::ShiftLeft) {
        SPRINT
    } else {
        WALK
    };
    let wish = wish.normalize_or_zero() * speed;
    let body = &mut player.body;
    body.vel[0] = wish.x;
    body.vel[2] = wish.z;
    if body.grounded && keys.pressed(KeyCode::Space) {
        body.vel[1] = JUMP;
    }
    let w = &world.world;
    step(body, time.delta_secs().min(MAX_DT), GRAVITY, |x, y, z| {
        w.voxel_at(x, y, z).is_solid()
    });
    transform.translation = eye(body);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}

/// `F2`: debug free camera on/off. Back on foot, the body lands where the camera is.
fn toggle_debug_fly(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut query: Single<(Entity, &mut Player, &Transform, Has<FreeCamera>)>,
) {
    if !keys.just_pressed(KeyCode::F2) {
        return;
    }
    let (entity, player, transform, flying) = &mut *query;
    if *flying {
        commands.entity(*entity).remove::<FreeCamera>();
        let t = transform.translation;
        player.body.pos = [f64::from(t.x), f64::from(t.y - EYE), f64::from(t.z)];
        player.body.vel = [0.0; 3];
        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        player.yaw = yaw;
        player.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    } else {
        commands.entity(*entity).insert(FreeCamera::default());
    }
}
