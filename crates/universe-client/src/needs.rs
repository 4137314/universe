//! Food and water.
//!
//! Real physiology on the game clock: an adult needs about 2500 kcal and
//! 2.5 L of water a day at rest in a temperate climate; hard work doubles
//! the burn, heat multiplies the sweat. A game day lasts [`DAY`] real
//! seconds. Both reserves run `0..=100` (percent of one day's need); at zero
//! the body starts consuming itself and health drains.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::biome::PlanetKind;
use universe_procgen::craft::Item;
use universe_render::{InWorld, WorldGen};

use crate::audio::Sfx;
use crate::crafting::CraftingOpen;
use crate::dialogue::{Dialogue, News};
use crate::inventory::Inventory;
use crate::player::Player;
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;

/// Real seconds in one game day of metabolism.
pub const DAY: f32 = 1_440.0;
/// Daily need, kcal.
pub const KCAL_PER_DAY: f32 = 2_500.0;
/// Daily need at rest in a temperate climate, litres.
pub const LITRES_PER_DAY: f32 = 2.5;
/// Health lost per second while starving or dehydrated.
const WASTING: f32 = 0.8;

/// Energy in an algae ration (about 150 g of dried spirulina), kcal.
pub const RATION_KCAL: f32 = 600.0;
/// Water in a flask, litres.
pub const FLASK_LITRES: f32 = 0.5;

/// Reserves, percent of one day's need.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Needs {
    pub food: f32,
    pub water: f32,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            food: 100.0,
            water: 100.0,
        }
    }
}

/// How much faster than temperate a planet makes you sweat.
#[must_use]
pub fn sweat(kind: PlanetKind) -> f32 {
    match kind {
        PlanetKind::Temperate => 1.0,
        // Cold air is dry, and breathing it costs water.
        PlanetKind::Frozen => 1.1,
        PlanetKind::Crystalline => 1.2,
        // Humid heat: sweat drips off instead of cooling.
        PlanetKind::Jungle => 1.5,
        PlanetKind::Volcanic => 1.8,
        // 40 °C dry heat: 6 L a day or more.
        PlanetKind::Desert => 2.4,
    }
}

impl Needs {
    /// Burns `dt` seconds at `exertion` (1 at rest, 2 sprinting) under a
    /// climate that multiplies water loss by `sweat`. Returns whether the
    /// body is wasting (a reserve is empty).
    pub fn tick(&mut self, dt: f32, exertion: f32, sweat: f32) -> bool {
        let day = dt / DAY * 100.0;
        self.food = (self.food - day * exertion).max(0.0);
        self.water = (self.water - day * exertion * sweat).max(0.0);
        self.food <= 0.0 || self.water <= 0.0
    }

    /// Eats or drinks `item`; false if it is not food or drink.
    pub fn consume(&mut self, item: Item) -> bool {
        match item {
            Item::Ration => {
                self.food = (self.food + 100.0 * RATION_KCAL / KCAL_PER_DAY).min(100.0);
            }
            Item::Flask => {
                self.water = (self.water + 100.0 * FLASK_LITRES / LITRES_PER_DAY).min(100.0);
            }
            _ => return false,
        }
        true
    }
}

#[derive(Debug, Default)]
pub struct NeedsPlugin;

impl Plugin for NeedsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Needs>().add_systems(
            Update,
            (
                metabolism,
                consume
                    .run_if(not(resource_exists::<ConsoleOpen>))
                    .run_if(not(resource_exists::<CraftingOpen>))
                    .run_if(not(resource_exists::<Dialogue>)),
            )
                .in_set(InWorld),
        );
    }
}

/// Walking pace, m/s; faster than this counts as hard work.
const WALK: f32 = 4.5;

fn metabolism(
    time: Res<Time>,
    world: Res<WorldGen>,
    player: Single<&Player>,
    mut needs: ResMut<Needs>,
    mut vitals: ResMut<Vitals>,
    mut news: ResMut<News>,
    mut warned: Local<bool>,
) {
    let dt = time.delta_secs();
    let [vx, _, vz] = player.body.vel;
    let exertion = if vx.hypot(vz) > WALK { 2.0 } else { 1.0 };
    let wasting = needs.tick(dt, exertion, sweat(world.world.planet.kind));
    if wasting {
        vitals.hurt(WASTING * dt);
    }
    let low = needs.food < 15.0 || needs.water < 15.0;
    if low && !*warned {
        news.post(&["suit: reserves low - eat a ration, drink a flask (RMB)".to_owned()]);
    }
    *warned = low;
}

/// `RMB` with a ration or flask in hand eats or drinks it.
fn consume(
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Single<&CursorOptions>,
    mut inventory: ResMut<Inventory>,
    mut needs: ResMut<Needs>,
    mut sfx: ResMut<Sfx>,
) {
    if cursor.grab_mode == CursorGrabMode::None || !mouse.just_pressed(MouseButton::Right) {
        return;
    }
    let Some(Some(item @ (Item::Ration | Item::Flask))) =
        inventory.hotbar.get(inventory.selected).copied()
    else {
        return;
    };
    if inventory.cargo.take(item) && needs.consume(item) {
        inventory.refresh_hotbar();
        sfx.play(universe_procgen::sound::Effect::Place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_body_lasts_a_day_at_rest() {
        let mut n = Needs::default();
        assert!(!n.tick(DAY * 0.99, 1.0, 1.0));
        assert!(n.food > 0.0 && n.food < 2.0, "{}", n.food);
        assert!(n.tick(DAY * 0.02, 1.0, 1.0), "empty after a day");
    }

    #[test]
    fn work_and_heat_cost_more() {
        let mut rest = Needs::default();
        let mut work = Needs::default();
        rest.tick(100.0, 1.0, 1.0);
        work.tick(100.0, 2.0, 1.0);
        assert!((100.0 - work.food) > 1.9 * (100.0 - rest.food));
        let mut desert = Needs::default();
        desert.tick(100.0, 1.0, sweat(PlanetKind::Desert));
        assert!(desert.water < rest.water);
        assert!(
            (desert.food - rest.food).abs() < 1e-3,
            "heat is about water"
        );
    }

    #[test]
    fn rations_and_flasks_refill_by_their_content() {
        let mut n = Needs {
            food: 10.0,
            water: 10.0,
        };
        assert!(n.consume(Item::Ration));
        assert!((n.food - (10.0 + 100.0 * RATION_KCAL / KCAL_PER_DAY)).abs() < 1e-3);
        assert!(n.consume(Item::Flask));
        assert!((n.water - (10.0 + 100.0 * FLASK_LITRES / LITRES_PER_DAY)).abs() < 1e-3);
        assert!(!n.consume(Item::Ammo));
        let mut full = Needs::default();
        full.consume(Item::Ration);
        assert!((full.food - 100.0).abs() < 1e-3, "capped");
    }

    #[test]
    fn deserts_are_thirstier_than_tundra() {
        assert!(sweat(PlanetKind::Desert) > 2.0);
        assert!((sweat(PlanetKind::Temperate) - 1.0).abs() < 1e-6);
        for k in PlanetKind::ALL {
            assert!(sweat(k) >= 1.0);
        }
    }
}
