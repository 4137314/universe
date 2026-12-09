//! First-person player: walks, sprints and jumps under gravity, collides with
//! the voxel world. `F2` toggles a debug noclip flight.

use bevy::camera::Projection;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_core::Seed;
use universe_procgen::crash::crash_site;
use universe_procgen::knowledge::Graph;
use universe_procgen::parkour::{ledge, wall_ahead};
use universe_procgen::physics::{Body, overlaps, spawn_point, step_climbing};
use universe_procgen::voxel::Voxel;
use universe_render::{InWorld, WorldReady};
use universe_render::{WorldCamera, WorldGen};

use crate::crafting::CraftingOpen;
use crate::dialogue::News;
use crate::keymap::{Action, Keymap};
use crate::knowledge::{CrashStart, Memory};
use crate::movement::{
    JumpTimers, MANTLE_TIME, SLIDE_TIME, accelerate, approach, head_bob, mantle_path, slide_speed,
};
use crate::settings::Settings;
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;

pub(crate) const HALF: [f32; 3] = [0.3, 0.9, 0.3];
/// Eye height above the body centre.
const EYE: f32 = 0.7;
const WALK: f32 = 4.5;
const SPRINT: f32 = 8.0;
const JUMP: f32 = 8.0;
/// Highest ledge walked up without jumping.
pub const STEP: f32 = 1.05;
/// How fast the camera catches up with the body after a step (per second).
const EYE_FOLLOW: f32 = 18.0;
/// Debug noclip speed (sprint multiplies it by 4).
const FLY: f32 = 12.0;
/// Climbing speed up a wall, voxels/s, and its energy cost per second.
const CLIMB: f32 = 3.2;
/// How far the eye drops in a slide.
const SLIDE_DUCK: f32 = 0.6;
const CLIMB_COST: f32 = 30.0;
/// Radians per pixel of mouse motion.
const SENSITIVITY: f32 = 0.002;
const PITCH_LIMIT: f32 = 1.5;
/// Longest frame the simulation accepts; physics sub-steps inside it.
const MAX_DT: f32 = 0.1;
/// How far to look for a street to spawn on.
const SPAWN_SEARCH: i32 = 2048;

/// A pull-up in progress: from, to, fraction done.
pub type Mantle = ([f64; 3], [f64; 3], f32);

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
    /// Pull-up in progress: from, to, fraction done.
    pub mantle: Option<Mantle>,
    /// Slide in progress: seconds in, direction.
    pub slide: Option<(f32, [f32; 2])>,
    /// Climbing a wall this frame.
    pub climbing: bool,
    /// Sprinting this frame.
    pub sprinting: bool,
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
            .init_resource::<Recoil>()
            .add_systems(WorldReady, spawn)
            .add_systems(
                Update,
                (
                    grab_cursor,
                    toggle_noclip,
                    (look, crate::moves::perform, walk, camera_feel)
                        .chain()
                        .in_set(PlayerMove),
                )
                    .in_set(InWorld),
            );
    }
}

/// Start column given on the command line (`--at X,Z`).
#[derive(Resource, Debug, Clone, Copy)]
pub struct SpawnAt(pub [i32; 2]);

fn spawn(
    mut commands: Commands,
    camera: Single<Entity, With<WorldCamera>>,
    world: Res<WorldGen>,
    at: Option<Res<SpawnAt>>,
    crash: Option<Res<CrashStart>>,
    (memory, mut news, session): (Res<Memory>, ResMut<News>, Res<crate::session::Session>),
) {
    let w = &world.world;
    let (x, z) = match (at, crash) {
        (Some(at), _) => (at.0[0], at.0[1]),
        (None, Some(crash)) => {
            commands.remove_resource::<CrashStart>();
            news.post(&[crate::knowledge::first_thoughts(
                Graph::embedded(),
                &memory.0,
                session.scenario,
            )]);
            let (x, z) = crash_site(w, Seed(crash.0));
            // The ship lies a few steps away.
            let (wx, wz) = (x + 5, z + 4);
            commands.insert_resource(crate::wreck::Wreckage(Some(crate::wreck::SavedWreck {
                wreck: universe_procgen::wreck::Wreck::generate(Seed(crash.0)),
                pos: [
                    f64::from(wx) + 0.5,
                    f64::from(w.surface_at(wx, wz)) + 1.5,
                    f64::from(wz) + 0.5,
                ],
            })));
            (x, z)
        }
        (None, None) => w.street_near(0, 0, SPAWN_SEARCH).unwrap_or((0, 0)),
    };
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
        mantle: None,
        slide: None,
        climbing: false,
        sprinting: false,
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
    (mut vitals, mut moves): (ResMut<Vitals>, ResMut<crate::moves::Moves>),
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
    } else if let Some((from, to, t)) = player.mantle {
        let t = t + dt / MANTLE_TIME;
        body.pos = mantle_path(from, to, t.min(1.0));
        body.vel = [0.0; 3];
        player.mantle = if t >= 1.0 {
            body.grounded = true;
            None
        } else {
            Some((from, to, t))
        };
        vitals.tick(dt, false, false);
    } else {
        let sprinting = sprint && vitals.can_sprint() && player.slide.is_none();
        player.sprinting = sprinting;
        let speed = if sprinting { SPRINT } else { WALK };
        // A roll or a flip carries the body; steering waits for it to end.
        // A dying body is not steered.
        if !moves.driving && !vitals.dead() {
            let [vx, vz] = accelerate(
                [body.vel[0], body.vel[2]],
                [wish.x, wish.z],
                speed,
                body.grounded,
                dt,
            );
            body.vel[0] = vx;
            body.vel[2] = vz;
        }
        let crouch = keys.just_pressed(map.key(Action::Descend)) && console.is_none();
        player.slide = slide(player.slide, body, sprinting, crouch, dt);
        let reaching = input.forward && held(map.key(Action::Jump));
        let (mantle, climbing) = free_run(body, player.yaw, reaching, &world, &mut vitals, dt);
        if mantle.is_some() {
            player.slide = None;
        }
        (player.mantle, player.climbing) = (mantle, climbing);
        if player.jump.tick(
            dt,
            body.grounded,
            moves.replay_jump
                || (keys.just_pressed(map.key(Action::Jump))
                    && console.is_none()
                    && !moves.took_jump
                    && !moves.busy),
        ) {
            body.vel[1] = JUMP;
            body.grounded = false;
        }
        let (was_grounded, falling) = (body.grounded, -body.vel[1]);
        step_climbing(body, dt, world.world.planet.gravity, STEP, |x, y, z| {
            world.voxel(x, y, z).is_solid()
        });
        if body.grounded && !was_grounded {
            // Paid next frame, when a landing roll may soften it.
            moves.landed = Some(falling);
        }
        let in_lava = touches(body, &world, Voxel::LAVA);
        let sprinting = sprinting || player.climbing;
        vitals.tick(dt, sprinting, in_lava);
        // The death move plays out first; then the body respawns.
        if vitals.dead() && moves.current().is_none() {
            info!("you died; respawning");
            *vitals = Vitals::default();
            let w = &world.world;
            let (x, z) = w.street_near(0, 0, SPAWN_SEARCH).unwrap_or((0, 0));
            body.pos = spawn_point(w, x, z, HALF[1]);
            body.vel = [0.0; 3];
        }
    }
    let mut target = eye(body);
    if player.slide.is_some() {
        target.y -= SLIDE_DUCK;
    }
    let snap = noclip || !player.eye_y.is_finite() || (player.eye_y - target.y).abs() > 3.0;
    player.eye_y = if snap {
        target.y
    } else {
        player.eye_y + (target.y - player.eye_y) * (1.0 - (-EYE_FOLLOW * dt).exp())
    };
    transform.translation = Vec3::new(target.x, player.eye_y, target.z);
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}

/// Climbing and pulling up: with forward and jump held, a reachable ledge
/// starts a pull-up, and a wall is climbed for as long as energy lasts.
fn free_run(
    body: &mut Body,
    yaw: f32,
    reaching: bool,
    world: &WorldGen,
    vitals: &mut Vitals,
    dt: f32,
) -> (Option<Mantle>, bool) {
    if !reaching {
        return (None, false);
    }
    let f = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
    let facing = [f.x, f.z];
    let solid = |x, y, z| world.voxel(x, y, z).is_solid();
    if let Some(to) = ledge(body, facing, solid) {
        return (Some((body.pos, to, 0.0)), false);
    }
    if !body.grounded && wall_ahead(body, facing, solid) && vitals.spend(CLIMB_COST * dt) {
        body.vel[1] = body.vel[1].max(CLIMB);
        return (None, true);
    }
    (None, false)
}

/// Upward kick still to be applied to the view, radians (weapons add to it).
#[derive(Resource, Debug, Default)]
pub struct Recoil(pub f32);

/// How fast a recoil kick is absorbed into the view, per second.
const RECOIL_RATE: f32 = 25.0;
/// Extra field of view, degrees, at full sprint and in a slide.
const SPRINT_FOV: f32 = 6.0;
const SLIDE_FOV: f32 = 10.0;

/// Camera feel on top of the simulated body: head bob, a wider view at
/// speed, and recoil eased into the aim.
/// Camera dip per m/s of landing speed, m/s of spring velocity.
const LANDING_DIP: f32 = 0.12;
/// The hardest landing dip, m/s.
const MAX_DIP: f32 = 1.5;
/// How fast the dip recovers, 1/s.
const DIP_STIFFNESS: f32 = 14.0;

fn camera_feel(
    time: Res<Time>,
    settings: Res<Settings>,
    third: Res<crate::avatar::ThirdPerson>,
    mut recoil: ResMut<Recoil>,
    mut camera: Single<(&mut Player, &mut Transform, &mut Projection)>,
    (mut walked, mut dip): (
        Local<(f32, f32, f32)>,
        Local<crate::character::spring::Spring>,
    ),
    moves: Res<crate::moves::Moves>,
) {
    let dt = time.delta_secs().min(MAX_DT);
    let (player, transform, projection) = &mut *camera;
    let (distance, pace, extra_fov) = &mut *walked;
    // Recoil: a fast but not instant climb of the aim.
    let kick = recoil.0 * (1.0 - (-RECOIL_RATE * dt).exp());
    recoil.0 -= kick;
    player.pitch = (player.pitch + kick).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    let [vx, _, vz] = player.body.vel;
    let speed = vx.hypot(vz);
    let target_pace = if player.body.grounded && !player.noclip && player.mantle.is_none() {
        (speed / SPRINT).min(1.0)
    } else {
        0.0
    };
    *pace = approach(*pace, target_pace, 10.0, dt);
    *distance += speed * dt;
    let target_fov = if player.slide.is_some() {
        SLIDE_FOV
    } else if player.sprinting {
        SPRINT_FOV
    } else {
        0.0
    };
    *extra_fov = approach(*extra_fov, target_fov, 6.0, dt);
    if let Projection::Perspective(p) = &mut **projection {
        p.fov = (settings.fov + *extra_fov).to_radians();
    }
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
    if third.0 {
        return;
    }
    let (bob, roll) = head_bob(*distance, *pace);
    // A landing pushes the view down; a critically damped spring brings it
    // back without a wobble.
    if let Some(speed) = moves.landed {
        dip.vel -= (speed * LANDING_DIP).min(MAX_DIP);
    }
    dip.step(0.0, DIP_STIFFNESS, dt);
    transform.translation.y += bob + dip.pos;
    transform.rotation *= Quat::from_rotation_z(roll);
    // Flips and rolls turn the view with the body (comfort setting).
    if let Some((m, elapsed)) = moves.state.current {
        let spec = universe_procgen::moves::MoveTable::embedded().get(m);
        if spec.camera_roll != [0.0, 0.0] {
            let [turn, side] =
                crate::moves::camera_roll(spec, elapsed, settings.acrobatic_camera.scale());
            // Forward turns pitch the view down; rightward ones roll it clockwise.
            transform.rotation *= Quat::from_rotation_x(-turn) * Quat::from_rotation_z(-side);
        }
    }
}

/// Advances a slide: starts one when crouching mid-sprint on the ground,
/// drives the body along it, and ends it when time runs out or the ground
/// is lost.
fn slide(
    slide: Option<(f32, [f32; 2])>,
    body: &mut Body,
    sprinting: bool,
    crouch: bool,
    dt: f32,
) -> Option<(f32, [f32; 2])> {
    let (t, dir) = match slide {
        Some(s) => s,
        None if sprinting && crouch && body.grounded => {
            let [vx, _, vz] = body.vel;
            let speed = vx.hypot(vz).max(1e-3);
            (0.0, [vx / speed, vz / speed])
        }
        None => return None,
    };
    if t > SLIDE_TIME || !body.grounded {
        return None;
    }
    let v = slide_speed(t, WALK);
    body.vel[0] = dir[0] * v;
    body.vel[2] = dir[1] * v;
    Some((t + dt, dir))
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
