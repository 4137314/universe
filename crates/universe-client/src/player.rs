//! First-person player: walks, sprints and jumps under gravity, collides with
//! the voxel world. `F2` toggles a debug noclip flight.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::physics::{Body, overlaps, spawn_point, step_climbing};
use universe_procgen::voxel::Voxel;
use universe_render::{InWorld, WorldReady};
use universe_render::{WorldCamera, WorldGen};

use crate::crafting::CraftingOpen;
use crate::keymap::{Action, Keymap};
use crate::movement::{JumpTimers, accelerate};
use crate::settings::Settings;
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;

const HALF: [f32; 3] = [0.3, 0.9, 0.3];
/// Eye height above the body centre.
const EYE: f32 = 0.7;
const WALK: f32 = 4.5;
const SPRINT: f32 = 8.0;
const JUMP: f32 = 8.0;
/// Highest ledge walked up without jumping.
const STEP: f32 = 1.05;
/// How fast the camera catches up with the body after a step (per second).
const EYE_FOLLOW: f32 = 18.0;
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
    /// Coyote time and jump buffering.
    pub jump: JumpTimers,
    /// Smoothed eye height, so stepping up a block glides instead of snapping.
    pub eye_y: f32,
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

/// The system set that moves the player; cameras and models follow it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerMove;

#[derive(Debug, Default)]
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Vitals>()
            .add_systems(WorldReady, spawn)
            .add_systems(
                Update,
                (
                    grab_cursor,
                    toggle_noclip,
                    (look, walk).chain().in_set(PlayerMove),
                )
                    .in_set(InWorld),
            );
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
        jump: JumpTimers::new(),
        eye_y: f32::NAN,
    };
    commands
        .entity(*camera)
        .insert((Transform::from_translation(eye(&player.body)), player));
}

pub fn eye(body: &Body) -> Vec3 {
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
    console: Option<Res<ConsoleOpen>>,
    crafting: Option<Res<CraftingOpen>>,
) {
    if console.is_none() && crafting.is_none() && mouse.just_pressed(MouseButton::Left) {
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
    settings: Res<Settings>,
    mut player: Single<&mut Player>,
) {
    if cursor.grab_mode == CursorGrabMode::None {
        return;
    }
    let k = SENSITIVITY * settings.sensitivity;
    player.yaw -= motion.delta.x * k;
    player.pitch = (player.pitch - motion.delta.y * k).clamp(-PITCH_LIMIT, PITCH_LIMIT);
}

#[allow(clippy::too_many_arguments)]
fn walk(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    world: Res<WorldGen>,
    console: Option<Res<ConsoleOpen>>,
    mut vitals: ResMut<Vitals>,
    mut query: Single<(&mut Player, &mut Transform)>,
) {
    let (player, transform) = &mut *query;
    // One deref, so the body and the jump timers can be borrowed separately.
    let player: &mut Player = player;
    let held = |k| console.is_none() && keys.pressed(k);
    let input = MoveInput {
        forward: held(map.key(Action::Forward)),
        back: held(map.key(Action::Back)),
        left: held(map.key(Action::Left)),
        right: held(map.key(Action::Right)),
    };
    let dt = time.delta_secs().min(MAX_DT);
    let wish = wish_direction(player.yaw, input);
    let sprint = held(map.key(Action::Sprint)) && wish != Vec3::ZERO;
    let noclip = player.noclip;
    let body = &mut player.body;
    if noclip {
        let vertical = f32::from(u8::from(held(map.key(Action::Jump))))
            - f32::from(u8::from(held(map.key(Action::Descend))));
        let speed = if sprint { FLY * 4.0 } else { FLY };
        let v = (wish + Vec3::Y * vertical) * speed * dt;
        body.vel = [0.0; 3];
        for (p, d) in body.pos.iter_mut().zip([v.x, v.y, v.z]) {
            *p += f64::from(d);
        }
    } else {
        let sprinting = sprint && vitals.can_sprint();
        let speed = if sprinting { SPRINT } else { WALK };
        let [vx, vz] = accelerate(
            [body.vel[0], body.vel[2]],
            [wish.x, wish.z],
            speed,
            body.grounded,
            dt,
        );
        body.vel[0] = vx;
        body.vel[2] = vz;
        if player.jump.tick(
            dt,
            body.grounded,
            keys.just_pressed(map.key(Action::Jump)) && console.is_none(),
        ) {
            body.vel[1] = JUMP;
            body.grounded = false;
        }
        let (was_grounded, falling) = (body.grounded, -body.vel[1]);
        step_climbing(body, dt, world.world.planet.gravity, STEP, |x, y, z| {
            world.voxel(x, y, z).is_solid()
        });
        if body.grounded && !was_grounded {
            vitals.land(falling);
        }
        let in_lava = touches(body, &world, Voxel::LAVA);
        vitals.tick(dt, sprinting, in_lava);
        if vitals.dead() {
            info!("you died; respawning");
            *vitals = Vitals::default();
            let w = &world.world;
            let (x, z) = w.street_near(0, 0, SPAWN_SEARCH).unwrap_or((0, 0));
            body.pos = spawn_point(w, x, z, HALF[1]);
            body.vel = [0.0; 3];
        }
    }
    let target = eye(body);
    let snap = noclip || !player.eye_y.is_finite() || (player.eye_y - target.y).abs() > 3.0;
    player.eye_y = if snap {
        target.y
    } else {
        player.eye_y + (target.y - player.eye_y) * (1.0 - (-EYE_FOLLOW * dt).exp())
    };
    transform.translation = Vec3::new(target.x, player.eye_y, target.z);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}

/// Whether the body overlaps or stands on a voxel of `material`.
fn touches(body: &Body, world: &WorldGen, material: Voxel) -> bool {
    let feet = Body {
        pos: [body.pos[0], body.pos[1] - 0.05, body.pos[2]],
        ..*body
    };
    overlaps(&feet, |x, y, z| world.voxel(x, y, z) == material)
}

/// `F2`: noclip on/off. Landing inside solid voxels moves the body to the
/// surface of its column instead of letting collision push it out.
fn toggle_noclip(
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    world: Res<WorldGen>,
    mut player: Single<&mut Player>,
) {
    if !keys.just_pressed(map.key(Action::Noclip)) {
        return;
    }
    player.noclip = !player.noclip;
    if !player.noclip && overlaps(&player.body, |x, y, z| world.voxel(x, y, z).is_solid()) {
        let [x, _, z] = player.body.pos.map(|p| p.floor() as i32);
        player.body.pos = spawn_point(&world.world, x, z, HALF[1]);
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
