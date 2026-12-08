//! The player's own body: a skinned suit, seen in third person (`F5`).

use bevy::prelude::*;
use universe_core::Seed;
use universe_procgen::creature::player_skin;
use universe_procgen::physics::raycast;
use universe_render::{InWorld, WorldReady};
use universe_render::{WorldCamera, WorldGen};

use crate::keymap::{Action, Keymap};
use crate::models::{Gait, spawn_model};
use crate::player::{Player, PlayerMove, eye};
use crate::settings::Settings;

/// Camera distance behind the head in third person, in voxels.
const BOOM: f32 = 4.0;

#[derive(Component)]
struct Avatar {
    skin: u32,
}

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
                (toggle, reskin, follow.after(PlayerMove)).in_set(InWorld),
            );
    }
}

fn spawn_avatar(
    commands: &mut Commands,
    skin: u32,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let root = commands
        .spawn((Transform::default(), Visibility::Hidden, Avatar { skin }))
        .id();
    let model = player_skin(Seed(u64::from(skin)));
    spawn_model(commands, root, &model, meshes, materials);
}

fn spawn(
    mut commands: Commands,
    settings: Res<Settings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    spawn_avatar(&mut commands, settings.skin, &mut meshes, &mut materials);
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, map: Res<Keymap>, mut third: ResMut<ThirdPerson>) {
    if keys.just_pressed(map.key(Action::ThirdPerson)) {
        third.0 = !third.0;
    }
}

/// Rebuilds the suit when the `skin` setting changes.
fn reskin(
    mut commands: Commands,
    settings: Res<Settings>,
    avatar: Single<(Entity, &Avatar)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (entity, current) = *avatar;
    if settings.is_changed() && current.skin != settings.skin {
        commands.entity(entity).despawn();
        spawn_avatar(&mut commands, settings.skin, &mut meshes, &mut materials);
    }
}

fn follow(
    time: Res<Time>,
    third: Res<ThirdPerson>,
    world: Res<WorldGen>,
    player: Single<&Player>,
    mut camera: Single<&mut Transform, (With<WorldCamera>, Without<Avatar>)>,
    mut avatar: Single<(&mut Transform, &mut Visibility, &mut Gait), With<Avatar>>,
) {
    let (transform, visibility, gait) = &mut *avatar;
    let body = &player.body;
    let feet = Vec3::new(
        body.pos[0] as f32,
        (body.pos[1] - f64::from(body.half[1])) as f32,
        body.pos[2] as f32,
    );
    let moved = feet.xz().distance(transform.translation.xz());
    transform.translation = feet;
    transform.rotation = Quat::from_rotation_y(player.yaw);
    gait.phase += moved / 1.6;
    let target = if body.grounded && moved > 0.001 {
        1.0
    } else {
        0.0
    };
    gait.stride += (target - gait.stride) * (8.0 * time.delta_secs()).min(1.0);
    **visibility = if third.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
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
