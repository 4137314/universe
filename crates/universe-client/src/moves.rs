//! The player's moves in the world: keys into the state machine
//! (`universe_procgen::moves`), its effects onto the body, stamina, fall
//! damage and learning by doing.

use bevy::prelude::*;
use universe_procgen::knowledge::ActionKind;
use universe_procgen::moves::{
    Ctx, Effects, Hit, Input, LANDING_FACTOR, MoveId, MoveState, MoveTable,
};
use universe_procgen::parkour::low_obstacle;
use universe_procgen::physics::ground_below;
use universe_render::WorldGen;

use crate::dialogue::News;
use crate::keymap::{Action, Keymap};
use crate::knowledge::{Memory, Sandbox};
use crate::movement::{time_to_ground, to_world};
use crate::player::{HALF, Player};
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;

/// A fall this high (voxels) teaches the landing roll by doing.
const BIG_DROP: f32 = 3.0;

/// The local player's moves.
#[derive(Resource, Debug, Default)]
pub struct Moves {
    pub state: MoveState,
    /// Inside a move's invulnerable frames.
    pub invulnerable: bool,
    /// A move drives the body: steering and plain jumps wait.
    pub driving: bool,
    /// A flip took this frame's jump press.
    pub took_jump: bool,
    /// A move is in its non-cancel window: the jump key waits (it is buffered).
    pub busy: bool,
    /// A jump buffered during a move replays this frame.
    pub replay_jump: bool,
    /// Speed of a landing not yet paid for in fall damage, voxels/s.
    pub landed: Option<f32>,
    /// A melee blow landing this frame, for combat.
    pub hit: Option<Hit>,
    /// The move that began this frame, if any.
    pub started: Option<MoveId>,
}

impl Moves {
    /// The running move, if any.
    #[must_use]
    pub fn current(&self) -> Option<MoveId> {
        self.state.current.map(|(m, _)| m)
    }
}

/// Whether the move drives the body (no steering while it runs).
fn drives(m: MoveId) -> bool {
    let spec = MoveTable::embedded().get(m);
    spec.distance > 0.0 || spec.height > 0.0
}

/// Reads the move keys and runs one frame of moves (before `walk`).
#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
pub fn perform(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    world: Res<WorldGen>,
    (console, sandbox, mut memory): (
        Option<Res<ConsoleOpen>>,
        Option<Res<Sandbox>>,
        ResMut<Memory>,
    ),
    (mut vitals, mut moves, mut news, session): (
        ResMut<Vitals>,
        ResMut<Moves>,
        ResMut<News>,
        Res<crate::session::Session>,
    ),
    mut player: Single<&mut Player>,
) {
    let dt = time.delta_secs().min(0.1);
    let free = console.is_none();
    let down = |a| free && keys.pressed(map.key(a));
    let tap = |a| free && keys.just_pressed(map.key(a));
    let axis = |p: bool, n: bool| f32::from(u8::from(p)) - f32::from(u8::from(n));
    let input = Input {
        dir: [
            axis(down(Action::Right), down(Action::Left)),
            axis(down(Action::Forward), down(Action::Back)),
        ],
        jump: tap(Action::Jump),
        dodge: tap(Action::Dodge),
        melee_pressed: tap(Action::Melee),
        melee_held: down(Action::Melee),
        melee_released: free && keys.just_released(map.key(Action::Melee)),
        reload: tap(Action::Reload),
    };
    let body = &player.body;
    let gravity = world.world.planet.gravity;
    let seconds_to_ground = (!body.grounded).then(|| {
        let feet = body.pos[1] - f64::from(HALF[1]);
        let (x, z) = (body.pos[0].floor() as i32, body.pos[2].floor() as i32);
        ground_below(x, feet, z, 64, |x, y, z| world.voxel(x, y, z).is_solid())
            .map_or(f32::INFINITY, |g| {
                time_to_ground((feet - g) as f32, -body.vel[1], gravity)
            })
    });
    // Sprinting into a knee-high block with room above: a vault, not a jump.
    let forward = to_world([0.0, 0.0, 1.0], player.yaw);
    let vault = input.jump
        && body.grounded
        && player.sprinting
        && moves.current().is_none()
        && low_obstacle(body, [forward[0], forward[2]], |x, y, z| {
            world.voxel(x, y, z).is_solid()
        });
    let fx = if vault {
        moves.state.force(MoveTable::embedded(), MoveId::Vault);
        let spec = MoveTable::embedded().get(MoveId::Vault);
        Effects {
            started: Some(MoveId::Vault),
            velocity: Some([
                0.0,
                (2.0 * gravity * 1.3).sqrt(),
                spec.distance / spec.duration,
            ]),
            stamina: spec.stamina,
            ..Effects::default()
        }
    } else {
        let mind = &memory.0;
        let knows = |n: &str| sandbox.is_some() || mind.knows(n);
        let ctx = Ctx {
            grounded: body.grounded,
            sprinting: player.sprinting,
            stamina: vitals.stamina,
            dead: vitals.dead(),
            seconds_to_ground,
            gravity,
            knows: &knows,
        };
        moves.state.step(MoveTable::embedded(), &input, &ctx, dt)
    };
    vitals.rest(dt);
    let _ = vitals.spend_stamina(fx.stamina);
    apply(&mut player, &fx);
    moves.invulnerable = fx.invulnerable;
    moves.hit = fx.hit;
    moves.started = fx.started;
    moves.took_jump = fx.started.is_some() && input.jump;
    moves.busy = moves.state.busy(MoveTable::embedded());
    moves.replay_jump = fx.plain_jump && !input.jump;
    moves.driving = moves.current().is_some_and(drives);
    // Learning by doing, and fall damage from last frame's landing.
    let mut events: Vec<&str> = fx.started.map(MoveId::id).into_iter().collect();
    if fx.plain_jump && player.sprinting {
        events.push("sprint_jump");
    }
    if fx.hit.is_some() && moves.current() == Some(MoveId::Melee3) {
        events.push("full_combo");
    }
    if let Some(speed) = moves.landed.take() {
        let factor = if fx.landing_roll { LANDING_FACTOR } else { 1.0 };
        vitals.land_scaled(speed, factor);
        if speed * speed / (2.0 * gravity.max(1e-3)) >= BIG_DROP {
            events.push("land_3m");
        }
    }
    for what in events {
        crate::knowledge::learn(
            &mut memory,
            &mut news,
            session.origin(),
            ActionKind::Move,
            what,
        );
    }
}

/// Applies a move's start to the body.
fn apply(player: &mut Player, fx: &Effects) {
    let Some(v) = fx.velocity else { return };
    let w = to_world(v, player.yaw);
    player.body.vel[0] = w[0];
    player.body.vel[2] = w[2];
    if w[1] > 0.0 {
        player.body.vel[1] = launch(player.body.vel[1], w[1], player.body.grounded);
        player.body.grounded = false;
    }
    player.slide = None;
}

/// Vertical speed after a move's launch of `up`: from the ground it is the
/// launch; in the air it adds to the fall, so a flip cannot cancel fall damage.
#[must_use]
pub fn launch(vy: f32, up: f32, grounded: bool) -> f32 {
    if grounded { up } else { vy + up }
}

/// The first-person camera's [pitch, roll] (radians) `elapsed` seconds into
/// a move: its turns eased in and out, times the comfort `scale`.
#[must_use]
pub fn camera_roll(spec: &universe_procgen::moves::MoveSpec, elapsed: f32, scale: f32) -> [f32; 2] {
    let t = (elapsed / spec.duration.max(1e-4)).clamp(0.0, 1.0);
    let eased = t * t * (3.0 - 2.0 * t);
    let k = std::f32::consts::TAU * eased * scale;
    [spec.camera_roll[0] * k, spec.camera_roll[1] * k]
}

/// Plugs the moves into the player's frame.
#[derive(Debug, Default)]
pub struct MovesPlugin;

impl Plugin for MovesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Moves>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_flip_adds_to_the_fall() {
        assert!((launch(-2.0, 6.0, true) - 6.0).abs() < 1e-6);
        assert!((launch(-30.0, 6.0, false) + 24.0).abs() < 1e-6);
    }
    use crate::settings::AcrobaticCamera;

    #[test]
    fn camera_roll_completes_a_turn() {
        let spec = MoveTable::embedded().get(MoveId::FlipBack);
        let tau = std::f32::consts::TAU;
        let end = camera_roll(spec, spec.duration, AcrobaticCamera::Full.scale());
        assert!((end[0] + tau).abs() < 1e-4, "{end:?}");
        assert!(camera_roll(spec, 0.0, 1.0)[0].abs() < 1e-6);
        let mid = camera_roll(spec, spec.duration / 2.0, 1.0)[0];
        assert!((mid + tau / 2.0).abs() < 1e-3, "eased, symmetric: {mid}");
        let side = MoveTable::embedded().get(MoveId::FlipRight);
        assert!((camera_roll(side, side.duration, 1.0)[1] - tau).abs() < 1e-4);
    }

    #[test]
    fn reduced_setting_scales() {
        let spec = MoveTable::embedded().get(MoveId::FlipFront);
        let full = camera_roll(spec, spec.duration, AcrobaticCamera::Full.scale())[0];
        let less = camera_roll(spec, spec.duration, AcrobaticCamera::Reduced.scale())[0];
        assert!((less - full * 0.35).abs() < 1e-4);
        assert!(camera_roll(spec, spec.duration, AcrobaticCamera::Off.scale())[0].abs() < 1e-6);
    }
}
