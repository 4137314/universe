//! The world being played: which save it belongs to, and keeping it saved.
//!
//! Saves go to `worlds/<slug>/` (see [`crate::save`]) on `F6`, every
//! [`AUTOSAVE`] seconds and on exit. Worlds started with only `--seed` (tests,
//! benchmarks) have no save directory and are never written.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use universe_procgen::scenario::Scenario;

use bevy::prelude::*;
use universe_core::Seed;
use universe_procgen::knowledge::{Graph, Mind};
use universe_render::{InWorld, WorldGen, WorldLoaded};

use crate::creatures::Lexicon;
use crate::dialogue::Politics;
use crate::inventory::Inventory;
use crate::keymap::{Action, Keymap};
use crate::knowledge::{CrashStart, Equipment, Helmet, Memory};
use crate::needs::Needs;
use crate::player::Player;
use crate::save::{self, PlayerState, WorldState};
use crate::ships::Possessions;
use crate::vitals::Vitals;

/// Seconds between autosaves.
pub const AUTOSAVE: f32 = 60.0;

/// The world in play.
#[derive(Resource, Debug, Clone)]
pub struct Session {
    pub name: String,
    pub seed: u64,
    /// Where saves go; `None` for throwaway worlds.
    pub dir: Option<PathBuf>,
    pub online: bool,
    /// Seed of the system's home world (see `universe_procgen::astro`).
    pub home: u64,
    /// World generation (1 intact cities, 2 ruins); peers must agree on it.
    pub generation: u8,
    /// Who else is left here; `None` on worlds from before scenarios.
    pub scenario: Option<Scenario>,
}

impl Session {
    /// The crash world's seed: the survivor's story (ship, captain, crew)
    /// is drawn from it wherever they travel.
    #[must_use]
    pub fn origin(&self) -> Seed {
        Seed(self.home)
    }

    /// Whether factions, dialogue and trade are on (always, on old worlds).
    #[must_use]
    pub fn people(&self) -> bool {
        self.scenario.is_none_or(Scenario::people)
    }
}

/// The scenario of a world: the saved one, else drawn from the seed for
/// ruined worlds; old intact worlds have none.
#[must_use]
pub fn scenario_for(saved: Option<Scenario>, generation: u8, seed: u64) -> Option<Scenario> {
    saved.or_else(|| (generation >= 2).then(|| Scenario::of(Seed(seed))))
}

/// Saved player state waiting for the player entity to exist.
#[derive(Resource, Debug)]
pub struct Pending(pub WorldState);

/// Status text of the last save, shown briefly on the HUD.
#[derive(Resource, Debug, Default)]
pub struct SaveNotice {
    pub text: String,
    pub left: f32,
}

#[derive(Debug, Default)]
pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveNotice>().add_systems(
            Update,
            (restore.run_if(resource_exists::<Pending>), autosave)
                .chain()
                .in_set(InWorld),
        );
        app.add_systems(Last, save_on_exit.run_if(resource_exists::<WorldLoaded>));
    }
}

#[cfg(test)]
mod scenario_tests {
    use super::scenario_for;
    use universe_core::Seed;
    use universe_procgen::scenario::Scenario;

    #[test]
    fn the_story_belongs_to_the_crash_world() {
        let s = super::Session {
            name: "Home - Oolo".into(),
            seed: 9,
            dir: None,
            online: false,
            home: 3,
            generation: 2,
            scenario: None,
        };
        assert_eq!(s.origin(), Seed(3));
    }

    #[test]
    fn saved_scenarios_stick_and_old_worlds_have_none() {
        assert_eq!(scenario_for(None, 1, 5), None);
        assert_eq!(scenario_for(None, 2, 5), Some(Scenario::of(Seed(5))));
        let other = Some(Scenario::Natives);
        assert_eq!(scenario_for(other, 2, 1), other);
    }
}

/// Starts a world: loads `dir` if it holds a save, else a fresh one from `seed`.
pub fn begin(commands: &mut Commands, name: &str, seed: u64, dir: Option<PathBuf>, online: bool) {
    let loaded = dir.as_deref().filter(|d| d.exists()).map(save::load);
    let mut home = None;
    let mut generation = 1;
    let mut saved = None;
    let seed = match loaded {
        Some(Ok((state, edits))) => {
            info!("loaded world \"{}\" ({} edits)", state.name, edits.len());
            let seed = state.seed;
            home = state.system;
            generation = state.generation;
            saved = state.scenario;
            commands.insert_resource(WorldGen::generated(Seed(seed), generation, edits));
            commands.insert_resource(Pending(state));
            seed
        }
        Some(Err(e)) => {
            // Never overwrite a save we could not read.
            error!("cannot load world: {e}; playing it without saving");
            commands.insert_resource(WorldGen::new(Seed(seed)));
            commands.insert_resource(Memory::default());
            commands.insert_resource(Equipment::default());
            commands.insert_resource(Session {
                name: name.to_owned(),
                seed,
                dir: None,
                online,
                home: seed,
                generation,
                scenario: None,
            });
            return;
        }
        None => {
            // A fresh world is a ruin of the second generation.
            generation = 2;
            commands.insert_resource(WorldGen::generated(
                Seed(seed),
                generation,
                universe_procgen::edits::Edits::default(),
            ));
            // A fresh world: the survivor wakes from the crash remembering little.
            commands.insert_resource(Memory(Mind::starting(Graph::embedded(), Seed(seed))));
            commands.insert_resource(Equipment {
                helmet: Helmet::Cracked,
                wrist: false,
            });
            commands.insert_resource(CrashStart(seed));
            seed
        }
    };
    commands.insert_resource(Session {
        name: name.to_owned(),
        seed,
        dir,
        online,
        home: home.unwrap_or(seed),
        generation,
        scenario: scenario_for(saved, generation, seed),
    });
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn restore(
    mut commands: Commands,
    pending: Res<Pending>,
    player: Option<Single<&mut Player>>,
    mut vitals: ResMut<Vitals>,
    mut needs: ResMut<Needs>,
    mut inventory: ResMut<Inventory>,
    mut lexicon: ResMut<Lexicon>,
    mut politics: Option<ResMut<Politics>>,
    mut possessions: ResMut<Possessions>,
    (mut memory, mut equipment, mut wreckage): (
        ResMut<Memory>,
        ResMut<Equipment>,
        ResMut<crate::wreck::Wreckage>,
    ),
) {
    let Some(mut player) = player else {
        return; // Spawned next frame.
    };
    let s = &pending.0;
    // Arrivals land wherever the world spawns them.
    if !s.arrival {
        player.body.pos = s.player.pos;
        player.body.vel = [0.0; 3];
        player.yaw = s.player.yaw;
        player.pitch = s.player.pitch;
        player.eye_y = f32::NAN;
    }
    *possessions = s.possessions.clone();
    memory.0 = s.knowledge.clone().unwrap_or_else(Mind::legacy);
    // Moves every survivor knows, for minds saved before athletics existed.
    memory.0.grant_innate(Graph::embedded());
    *equipment = Equipment {
        helmet: s.helmet,
        wrist: s.wrist,
    };
    wreckage.0.clone_from(&s.wreck);
    vitals.health = s.player.health;
    vitals.energy = s.player.energy;
    needs.food = s.player.food;
    needs.water = s.player.water;
    *inventory = Inventory::from_saved(&s.inventory);
    lexicon.0 = universe_procgen::language::Knowledge::from_entries(&s.lexicon);
    if let (Some(politics), Some(saved)) = (politics.as_mut(), &s.society) {
        // Only if the save matches this world's factions.
        if saved.factions.len() == politics.0.factions.len() {
            politics.0 = saved.clone();
        }
    }
    if let (Some(politics), Some(credits)) = (politics.as_mut(), s.credits_in) {
        politics.0.credits = credits;
    }
    commands.remove_resource::<Pending>();
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Saver<'w, 's> {
    session: Option<Res<'w, Session>>,
    pending: Option<Res<'w, Pending>>,
    world: Res<'w, WorldGen>,
    player: Option<Single<'w, 's, &'static Player>>,
    vitals: Res<'w, Vitals>,
    needs: Res<'w, Needs>,
    inventory: Res<'w, Inventory>,
    lexicon: Res<'w, Lexicon>,
    politics: Option<Res<'w, Politics>>,
    possessions: Res<'w, Possessions>,
    memory: Res<'w, Memory>,
    equipment: Res<'w, Equipment>,
    wreckage: Res<'w, crate::wreck::Wreckage>,
}

impl Saver<'_, '_> {
    /// Everything about the session worth keeping; `None` before the save
    /// has been restored (it would overwrite it with a fresh spawn).
    pub fn state(&self) -> Option<WorldState> {
        let session = self.session.as_deref()?;
        if self.pending.is_some() {
            return None;
        }
        let player = self.player.as_deref()?;
        Some(WorldState {
            name: session.name.clone(),
            seed: session.seed,
            saved_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            player: PlayerState {
                pos: player.body.pos,
                yaw: player.yaw,
                pitch: player.pitch,
                health: self.vitals.health,
                energy: self.vitals.energy,
                food: self.needs.food,
                water: self.needs.water,
            },
            inventory: self.inventory.to_saved(),
            lexicon: self.lexicon.0.entries(),
            society: self.politics.as_deref().map(|p| p.0.clone()),
            possessions: (*self.possessions).clone(),
            system: Some(session.home),
            arrival: false,
            credits_in: None,
            knowledge: (!self.memory.0.legacy).then(|| self.memory.0.clone()),
            helmet: self.equipment.helmet,
            wrist: self.equipment.wrist,
            wreck: self.wreckage.0.clone(),
            generation: session.generation,
            scenario: session.scenario,
        })
    }

    /// The player's changes to this world.
    pub fn edits(&self) -> &universe_procgen::edits::Edits {
        &self.world.edits
    }

    /// The saves directory and this world's session, if it saves at all.
    pub fn root(&self) -> Option<(std::path::PathBuf, &Session)> {
        let session = self.session.as_deref()?;
        Some((session.dir.as_deref()?.parent()?.to_path_buf(), session))
    }

    /// Writes the world if it has a save directory; returns a status line.
    pub fn save(&self) -> Option<String> {
        let (dir, session) = self.root()?;
        let state = self.state()?;
        Some(match save::save(&dir, &state, &self.world.edits) {
            Ok(_) => format!("saved \"{}\"", session.name),
            Err(e) => {
                error!("save failed: {e}");
                format!("SAVE FAILED: {e}")
            }
        })
    }
}

fn autosave(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    saver: Saver,
    mut notice: ResMut<SaveNotice>,
    mut since: Local<f32>,
) {
    *since += time.delta_secs();
    notice.left = (notice.left - time.delta_secs()).max(0.0);
    if keys.just_pressed(map.key(Action::Save)) || *since >= AUTOSAVE {
        *since = 0.0;
        if let Some(text) = saver.save() {
            notice.text = text;
            notice.left = 2.5;
        }
    }
}

fn save_on_exit(mut exits: MessageReader<AppExit>, saver: Saver) {
    if exits.read().next().is_some()
        && let Some(text) = saver.save()
    {
        info!("{text}");
    }
}
