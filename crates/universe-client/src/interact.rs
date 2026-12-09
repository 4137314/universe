//! Looking at, mining and placing voxels.
//!
//! Holding `LMB` digs the targeted block with the best tool carried: how long
//! it takes follows the material's real strength and the tool's power (see
//! `universe_procgen::matter`). `RMB` places the selected hotbar block
//! against the targeted face; `1`–`9` and the mouse wheel pick the slot.

use std::fmt::Write as _;

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_net::protocol::GameMessage;
use universe_procgen::artefact;
use universe_procgen::matter::{Tool, dig_time, material};
use universe_procgen::physics::{Hit, overlaps, raycast};
use universe_procgen::sound::Effect;
use universe_procgen::voxel::Voxel;
use universe_render::InWorld;
use universe_render::{DirtyChunks, WorldCamera, WorldGen};

use crate::audio::Sfx;
use crate::character::{OneShot, OneShots};
use crate::crafting::CraftingOpen;
use crate::dialogue::Dialogue;
use crate::inventory::{Dug, Inventory, SLOTS};
use crate::player::Player;
use crate::settings_ui::ConsoleOpen;

/// How far the player reaches, in voxels.
const REACH: f32 = 6.0;

/// The block under the crosshair, if any.
#[derive(Resource, Debug, Default)]
pub struct Target(pub Option<Hit>);

/// Progress of the dig in hand, and a line for the HUD.
#[derive(Resource, Debug, Default)]
pub struct Digging {
    pub cell: Option<[i32; 3]>,
    /// Fraction done, `0..1`.
    pub progress: f32,
    pub status: String,
    /// Seconds the status stays visible.
    pub status_left: f32,
}

impl Digging {
    pub(crate) fn say(&mut self, text: String) {
        self.status = text;
        self.status_left = 2.5;
    }
}

/// The weakest tool that can dig `voxel`, for hints.
fn tool_for(voxel: Voxel) -> Option<Tool> {
    Tool::ALL
        .into_iter()
        .find(|&t| dig_time(t, voxel).is_some())
}

#[derive(Debug, Default)]
pub struct InteractPlugin;

impl Plugin for InteractPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Target>()
            .init_resource::<Inventory>()
            .init_resource::<Digging>()
            .add_systems(
                Update,
                (
                    aim,
                    (mine_and_place, select_slot, crate::knowledge::study)
                        .run_if(not(resource_exists::<ConsoleOpen>))
                        .run_if(not(resource_exists::<CraftingOpen>))
                        .run_if(not(resource_exists::<Dialogue>)),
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

/// What digging (or dismantling) a voxel teaches.
fn learn_from_dig(
    memory: &mut crate::knowledge::Memory,
    news: &mut crate::dialogue::News,
    (seed, origin): (universe_core::Seed, universe_core::Seed),
    voxel: Voxel,
    cell: [i32; 3],
) {
    if let Some(m) = material(voxel) {
        crate::knowledge::learn(
            memory,
            news,
            origin,
            universe_procgen::knowledge::ActionKind::Dig,
            m.name,
        );
    }
    if artefact::kind(voxel) == Some(artefact::Kind::Device) {
        let id = artefact::teaches(universe_procgen::knowledge::Graph::embedded(), seed, cell);
        crate::knowledge::studied(memory, news, origin, id);
    }
}

/// Whether a workbench stands within reach, so a device can be dismantled.
fn bench_near(player: &Player, world: &WorldGen) -> bool {
    let p = player.body.pos.map(|c| c.floor() as i32);
    let here = crate::crafting::stations_near(p, |x, y, z| world.voxel(x, y, z));
    crate::knowledge::may_dismantle(&here)
}

/// What the survivor learns from: their mind, the HUD line, and the session
/// (whose crash world names the memories).
type Learning<'w> = (
    ResMut<'w, crate::knowledge::Memory>,
    ResMut<'w, crate::dialogue::News>,
    Res<'w, crate::session::Session>,
);

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn mine_and_place(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Single<&CursorOptions>,
    target: Res<Target>,
    player: Single<&Player>,
    mut world: ResMut<WorldGen>,
    mut dirty: ResMut<DirtyChunks>,
    mut inventory: ResMut<Inventory>,
    mut digging: ResMut<Digging>,
    mut sfx: ResMut<Sfx>,
    (mut outbox, mut shots): (ResMut<crate::network::Outbox>, ResMut<OneShots>),
    (mut memory, mut news, session): Learning,
    mut was_locked: Local<bool>,
) {
    digging.status_left = (digging.status_left - time.delta_secs()).max(0.0);
    // The click that captures the mouse must not also dig.
    let locked = cursor.grab_mode != CursorGrabMode::None;
    let armed = *was_locked && locked;
    *was_locked = locked;
    let hit = target.0.filter(|_| armed);
    if !mouse.pressed(MouseButton::Left) || hit.is_none() {
        digging.cell = None;
        digging.progress = 0.0;
    }
    let Some(hit) = hit else {
        return;
    };
    let [x, y, z] = hit.cell;
    let armed_weapon = matches!(
        inventory.hotbar[inventory.selected],
        Some(universe_procgen::craft::Item::Weapon(_))
    );
    if mouse.pressed(MouseButton::Left) && !armed_weapon {
        let voxel = world.voxel(x, y, z);
        let device = artefact::kind(voxel) == Some(artefact::Kind::Device);
        if device && !bench_near(&player, &world) {
            if mouse.just_pressed(MouseButton::Left) {
                digging.say("a device: put a workbench beside it to take it apart".into());
            }
            return;
        }
        let tool = inventory.cargo.best_tool();
        let Some(seconds) = dig_time(tool, voxel) else {
            if mouse.just_pressed(MouseButton::Left) {
                let what = material(voxel).map_or("this", |m| m.name);
                let advice = tool_for(voxel).map_or_else(
                    || format!("{what} cannot be dug"),
                    |t| format!("{what} needs a {}", t.name()),
                );
                digging.say(advice);
            }
            return;
        };
        if digging.cell != Some(hit.cell) {
            digging.cell = Some(hit.cell);
            digging.progress = 0.0;
        }
        digging.progress += time.delta_secs() / seconds;
        shots.0.push(OneShot::Dig);
        if digging.progress >= 1.0 {
            digging.cell = None;
            digging.progress = 0.0;
            let line = match inventory.dig(voxel) {
                Dug::Item(item) => format!("picked up {}", item.name()),
                Dug::Resources { kept, lost } => {
                    let parts: Vec<String> = kept
                        .iter()
                        .map(|(r, kg)| format!("{} {kg:.1} kg", r.symbol()))
                        .collect();
                    let mut line = format!("+ {}", parts.join("  "));
                    if lost > 0.01 {
                        let _ = write!(line, "   (cargo full: {lost:.1} kg dumped)");
                    }
                    line
                }
            };
            digging.say(line);
            learn_from_dig(
                &mut memory,
                &mut news,
                (world.world.seed, session.origin()),
                voxel,
                hit.cell,
            );
            world.set(hit.cell, Voxel::AIR, &mut dirty);
            outbox.0.push(GameMessage::Edit {
                cell: hit.cell,
                voxel: Voxel::AIR.0,
            });
        }
    } else if mouse.just_pressed(MouseButton::Right) {
        let cell: [i32; 3] = std::array::from_fn(|a| hit.cell[a] + hit.normal[a]);
        let into_player = overlaps(&player.body, |cx, cy, cz| [cx, cy, cz] == cell);
        if into_player || world.voxel(cell[0], cell[1], cell[2]).is_solid() {
            return;
        }
        if let Some(voxel) = inventory.take_selected() {
            world.set(cell, voxel, &mut dirty);
            outbox.0.push(GameMessage::Edit {
                cell,
                voxel: voxel.0,
            });
            sfx.play(Effect::Place);
            shots.0.push(OneShot::Interact);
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
