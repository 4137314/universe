//! The player's own body: the survivor, in first person (head hidden) and
//! in third person (`F5`).

use bevy::prelude::*;
use universe_procgen::craft::Item;
use universe_procgen::physics::raycast;
use universe_render::{InWorld, WorldReady};
use universe_render::{WorldCamera, WorldGen};

use crate::character::{
    BodyState, FullLayer, OneShot, OneShots, Survivor, SurvivorAssets, lod_for, spawn_survivor,
};
use crate::inventory::Inventory;
use crate::keymap::{Action, Keymap};
use crate::player::{Player, PlayerMove, eye};
use crate::settings::Settings;
use crate::vitals::Vitals;

/// Camera distance behind the head in third person, in voxels.
const BOOM: f32 = 4.0;
/// The survivor is modelled 1.9 m tall; the player's box is 1.8 m.
pub const SURVIVOR_SCALE: f32 = 1.8 / 1.9;
/// Landing faster than this (m/s) shows a landing; faster than the second,
/// a hard one.
const LAND: [f32; 2] = [4.0, 9.0];

#[derive(Component)]
struct Avatar;

/// Whether the camera is behind the player.
#[derive(Resource, Debug, Default)]
pub struct ThirdPerson(pub bool);

#[derive(Debug, Default)]
pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ThirdPerson>()
            .add_systems(WorldReady, spawn)
            .add_systems(
                Update,
                (toggle, (follow, animate).after(PlayerMove)).in_set(InWorld),
            );
    }
}

fn spawn(mut commands: Commands, assets: Res<SurvivorAssets>, settings: Res<Settings>) {
    let me = spawn_survivor(&mut commands, &assets, lod_for(settings.quality, 0.0));
    commands.entity(me).insert((
        Avatar,
        FullLayer,
        Transform::from_scale(Vec3::splat(SURVIVOR_SCALE)),
    ));
}

/// In first person the body stands this far (m) behind the camera, so the
/// neck and shoulders are behind the near plane while chest and legs show
/// when looking down.
const BODY_BEHIND: f32 = 0.3;

/// Where the body stands relative to the player's feet.
#[must_use]
pub fn body_offset(third_person: bool, yaw: f32) -> Vec3 {
    if third_person {
        Vec3::ZERO
    } else {
        Quat::from_rotation_y(yaw) * Vec3::Z * BODY_BEHIND
    }
}

/// The landing clip for a vertical impact speed (m/s, downward positive).
#[must_use]
pub fn landing(impact: f32) -> Option<OneShot> {
    if impact > LAND[1] {
        Some(OneShot::LandHard)
    } else if impact > LAND[0] {
        Some(OneShot::LandSoft)
    } else {
        None
    }
}

/// Turning speed (rad/s, left positive) between two yaws, whatever number
/// of whole turns separates them.
#[must_use]
pub fn turn_rate(before: f32, now: f32, dt: f32) -> f32 {
    wrap(now - before) / dt.max(1e-4)
}

/// Wraps an angle difference into `(-pi, pi]`.
fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    a - t * ((a + std::f32::consts::PI) / t).floor()
}

/// What the player's body is doing, for the survivor's clips.
#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn animate(
    time: Res<Time>,
    third: Res<ThirdPerson>,
    player: Single<&Player>,
    vitals: Res<Vitals>,
    inventory: Res<Inventory>,
    assets: Res<SurvivorAssets>,
    (mut shots, moves): (ResMut<OneShots>, Res<crate::moves::Moves>),
    mut avatar: Single<&mut Survivor, With<Avatar>>,
    mut last: Local<Option<(f32, f32, bool)>>,
) {
    let dt = time.delta_secs().max(1e-4);
    let body = &player.body;
    let speed = Vec2::new(body.vel[0], body.vel[2]).length();
    let armed = matches!(
        inventory.hotbar.get(inventory.selected),
        Some(Some(Item::Weapon(_)))
    );
    let (yaw, vy, grounded) = last.unwrap_or((player.yaw, 0.0, true));
    avatar.state = BodyState {
        speed,
        grounded: body.grounded,
        crouched: false,
        climbing: player.climbing,
        mantling: player.mantle.is_some(),
        sliding: player.slide.is_some(),
        // Shouldering the rifle while (nearly) still; on the move the legs win.
        aiming: armed && speed < 0.5,
        fall_speed: -body.vel[1],
        dead: vitals.dead(),
        act: moves.current(),
    };
    avatar.look_pitch = player.pitch;
    avatar.yaw_rate = turn_rate(yaw, player.yaw, dt);
    avatar.headless = !third.0;
    if let Some(shot) = landing(-vy).filter(|_| body.grounded && !grounded) {
        avatar.trigger(&assets, shot);
    }
    for shot in shots.0.drain(..) {
        // Shots always restart; anything else waits for the current one.
        if shot == OneShot::Fire || avatar.layer.shot().is_none() {
            avatar.trigger(&assets, shot);
        }
    }
    *last = Some((player.yaw, body.vel[1], body.grounded));
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, map: Res<Keymap>, mut third: ResMut<ThirdPerson>) {
    if keys.just_pressed(map.key(Action::ThirdPerson)) {
        third.0 = !third.0;
    }
}

fn follow(
    third: Res<ThirdPerson>,
    world: Res<WorldGen>,
    player: Single<&Player>,
    mut camera: Single<&mut Transform, (With<WorldCamera>, Without<Avatar>)>,
    mut avatar: Single<&mut Transform, With<Avatar>>,
) {
    let body = &player.body;
    avatar.translation = Vec3::new(
        body.pos[0] as f32,
        (body.pos[1] - f64::from(body.half[1])) as f32,
        body.pos[2] as f32,
    ) + body_offset(third.0, player.yaw);
    avatar.rotation = Quat::from_rotation_y(player.yaw);
    if third.0 {
        // Pull the camera back, stopping short of any wall behind the head.
        let head = eye(body);
        let back = -camera.forward().as_vec3();
        let hit = raycast(
            head.as_dvec3().to_array(),
            back.to_array(),
            BOOM,
            |x, y, z| world.voxel(x, y, z).is_solid(),
        );
        let dist = hit.map_or(BOOM, |h| {
            let centre = IVec3::from_array(h.cell).as_vec3() + Vec3::splat(0.5);
            (centre.distance(head) - 0.9).max(0.3)
        });
        camera.translation = head + back * dist;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_person_body_stands_behind_the_camera() {
        assert_eq!(body_offset(true, 1.0), Vec3::ZERO);
        let back = body_offset(false, 0.0);
        assert!((back - Vec3::new(0.0, 0.0, 0.3)).length() < 1e-6, "{back}");
        let turned = body_offset(false, std::f32::consts::FRAC_PI_2);
        assert!(
            (turned - Vec3::new(0.3, 0.0, 0.0)).length() < 1e-5,
            "{turned}"
        );
    }

    #[test]
    fn landings_by_impact() {
        assert_eq!(landing(2.0), None);
        assert_eq!(landing(6.0), Some(OneShot::LandSoft));
        assert_eq!(landing(12.0), Some(OneShot::LandHard));
    }

    #[test]
    fn turn_rate_ignores_whole_turns() {
        let tau = std::f32::consts::TAU;
        assert!((turn_rate(0.0, 0.1, 0.1) - 1.0).abs() < 1e-4);
        assert!(
            (turn_rate(0.0, 3.0 * tau + 0.1, 0.1) - 1.0).abs() < 1e-3,
            "a peer that spun"
        );
        assert!((turn_rate(-5.0 * tau, -5.0 * tau - 0.2, 0.1) + 2.0).abs() < 1e-3);
    }

    #[test]
    fn yaw_differences_wrap() {
        assert!((wrap(0.1) - 0.1).abs() < 1e-6);
        assert!((wrap(std::f32::consts::TAU - 0.1) + 0.1).abs() < 1e-5);
    }
}
