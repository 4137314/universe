//! Looking at, mining and placing voxels.
//!
//! `LMB` mines the targeted block into the inventory, `RMB` places the
//! selected hotbar material against the targeted face, `1`–`9` and the mouse
//! wheel pick the hotbar slot.

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::physics::{Hit, overlaps, raycast};
use universe_procgen::voxel::Voxel;
use universe_render::InWorld;
use universe_render::{DirtyChunks, WorldCamera, WorldGen};

use crate::inventory::{Inventory, SLOTS};
use crate::player::Player;
use crate::settings_ui::ConsoleOpen;

/// How far the player reaches, in voxels.
const REACH: f32 = 6.0;

/// The block under the crosshair, if any.
#[derive(Resource, Debug, Default)]
pub struct Target(pub Option<Hit>);

#[derive(Debug, Default)]
pub struct InteractPlugin;

impl Plugin for InteractPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Target>()
            .init_resource::<Inventory>()
            .add_systems(
                Update,
                (
                    aim,
                    (mine_and_place, select_slot).run_if(not(resource_exists::<ConsoleOpen>)),
                )
                    .chain()
                    .in_set(InWorld),
            );
    }
}

fn aim(
    world: Res<WorldGen>,
    camera: Single<&Transform, With<WorldCamera>>,
    player: Single<&Player>,
    mut target: ResMut<Target>,
    mut gizmos: Gizmos,
) {
    // Aim from the eyes, not the camera, so third person reaches the same.
    let origin = crate::player::eye(&player.body).as_dvec3().to_array();
    let dir = camera.forward().as_vec3().to_array();
    target.0 = raycast(origin, dir, REACH, |x, y, z| {
        world.voxel(x, y, z).is_solid()
    });
    if let Some(hit) = target.0 {
        let centre = IVec3::from_array(hit.cell).as_vec3() + Vec3::splat(0.5);
        gizmos.cube(
            Transform::from_translation(centre).with_scale(Vec3::splat(1.01)),
            Color::srgb(0.3, 1.0, 1.0),
        );
    }
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn mine_and_place(
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Single<&CursorOptions>,
    target: Res<Target>,
    player: Single<&Player>,
    mut world: ResMut<WorldGen>,
    mut dirty: ResMut<DirtyChunks>,
    mut inventory: ResMut<Inventory>,
    mut was_locked: Local<bool>,
) {
    // The click that captures the mouse must not also mine.
    let locked = cursor.grab_mode != CursorGrabMode::None;
    let armed = *was_locked && locked;
    *was_locked = locked;
    let Some(hit) = target.0.filter(|_| armed) else {
        return;
    };
    let [x, y, z] = hit.cell;
    if mouse.just_pressed(MouseButton::Left) {
        let voxel = world.voxel(x, y, z);
        inventory.add(voxel);
        world.set(hit.cell, Voxel::AIR, &mut dirty);
    } else if mouse.just_pressed(MouseButton::Right) {
        let cell: [i32; 3] = std::array::from_fn(|a| hit.cell[a] + hit.normal[a]);
        let into_player = overlaps(&player.body, |cx, cy, cz| [cx, cy, cz] == cell);
        if into_player || world.voxel(cell[0], cell[1], cell[2]).is_solid() {
            return;
        }
        if let Some(voxel) = inventory.take_selected() {
            world.set(cell, voxel, &mut dirty);
        }
    }
}

fn select_slot(
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut inventory: ResMut<Inventory>,
) {
    const DIGITS: [KeyCode; SLOTS] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    if let Some(slot) = DIGITS.iter().position(|k| keys.just_pressed(*k)) {
        inventory.selected = slot;
    }
    if scroll.delta.y != 0.0 {
        inventory.scroll(-scroll.delta.y.signum() as i32);
    }
}
