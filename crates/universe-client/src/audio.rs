//! Procedural sound: every effect, voice and ambience is synthesised by
//! `universe_procgen::sound` and played from memory, so the binary carries no
//! audio files. Systems ask for sounds through [`Sfx`]; footsteps and pain are
//! inferred here from the player's state.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::audio::{AudioPlayer, AudioSource, GlobalVolume, PlaybackSettings, Volume};
use bevy::prelude::*;
use universe_core::Seed;
use universe_procgen::sound::{Effect, ambience, effect, to_wav, voice};
use universe_procgen::voxel::Voxel;
use universe_render::{InWorld, WorldGen, WorldReady};

use crate::interact::Digging;
use crate::player::Player;
use crate::settings::Settings;
use crate::vitals::Vitals;

/// Variations kept per effect, picked in turn so repeats do not drone.
const VARIANTS: u64 = 4;
/// Metres walked between footsteps.
const STRIDE: f32 = 1.7;
/// Seconds between pick strikes while digging.
const STRIKE: f32 = 0.35;
/// Length of the ambience loop, s.
const AMBIENCE: f32 = 12.0;

/// Sounds requested this frame.
#[derive(Resource, Debug, Default)]
pub struct Sfx(Vec<Cue>);

#[derive(Debug, Clone)]
enum Cue {
    Effect(Effect),
    Voice(Seed, Vec<String>),
}

impl Sfx {
    pub fn play(&mut self, effect: Effect) {
        self.0.push(Cue::Effect(effect));
    }

    /// An alien of language `species` saying `words`.
    pub fn say(&mut self, species: u64, words: &str) {
        let words = words.split_whitespace().map(str::to_owned).collect();
        self.0.push(Cue::Voice(Seed(species), words));
    }
}

/// Synthesised effects, made on first use.
#[derive(Resource, Default)]
struct Bank {
    effects: HashMap<(Effect, u64), Handle<AudioSource>>,
    turn: u64,
}

#[derive(Debug, Default)]
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Sfx>()
            .init_resource::<Bank>()
            .add_systems(WorldReady, start_ambience)
            .add_systems(Update, volume)
            .add_systems(
                Update,
                (footsteps, pick_strikes, pain, play)
                    .chain()
                    .in_set(InWorld),
            );
    }
}

fn source(samples: &[f32]) -> AudioSource {
    AudioSource {
        bytes: Arc::from(to_wav(samples)),
    }
}

fn volume(settings: Res<Settings>, mut global: ResMut<GlobalVolume>) {
    if settings.is_changed() {
        global.volume = Volume::Linear(settings.volume.clamp(0.0, 1.0));
    }
}

fn start_ambience(
    mut commands: Commands,
    world: Res<WorldGen>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    let samples = ambience(world.world.seed.derive("ambience"), AMBIENCE);
    let handle = sources.add(source(&samples));
    commands.spawn((
        AudioPlayer(handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.35)),
    ));
}

/// The voxel under the player's feet.
fn underfoot(world: &WorldGen, player: &Player) -> Voxel {
    let [x, y, z] = player.body.pos;
    let feet = y - f64::from(player.body.half[1]) - 0.05;
    world.voxel(x.floor() as i32, feet.floor() as i32, z.floor() as i32)
}

fn footsteps(
    world: Res<WorldGen>,
    player: Single<&Player>,
    mut sfx: ResMut<Sfx>,
    mut walked: Local<(f32, Option<[f64; 3]>)>,
) {
    let pos = player.body.pos;
    let (distance, last) = &mut *walked;
    // Take-off: last frame on the ground, now rising fast.
    if last.is_some() && !player.body.grounded && player.body.vel[1] > 3.0 && *distance >= 0.0 {
        sfx.play(Effect::Jump);
        // Negative until landing, so one jump makes one sound.
        *distance = -1.0;
    }
    if player.body.grounded && *distance < 0.0 {
        *distance = 0.0;
    }
    if let Some(prev) = *last
        && player.body.grounded
    {
        let dx = (pos[0] - prev[0]) as f32;
        let dz = (pos[2] - prev[2]) as f32;
        *distance += dx.hypot(dz);
    }
    *last = Some(pos);
    if *distance >= STRIDE {
        *distance = 0.0;
        sfx.play(Effect::Step(underfoot(&world, &player)));
    }
}

fn pick_strikes(
    time: Res<Time>,
    world: Res<WorldGen>,
    digging: Res<Digging>,
    mut sfx: ResMut<Sfx>,
    mut since: Local<f32>,
) {
    let Some([x, y, z]) = digging.cell else {
        *since = STRIKE;
        return;
    };
    *since += time.delta_secs();
    if *since >= STRIKE {
        *since = 0.0;
        sfx.play(Effect::Mine(world.voxel(x, y, z)));
    }
}

fn pain(
    vitals: Res<Vitals>,
    mut sfx: ResMut<Sfx>,
    mut last: Local<Option<f32>>,
    mut cooldown: Local<f32>,
    time: Res<Time>,
) {
    *cooldown = (*cooldown - time.delta_secs()).max(0.0);
    let before = last.replace(vitals.health).unwrap_or(vitals.health);
    // Hits, not the slow drain of lava or regeneration.
    if before - vitals.health > 2.0 && *cooldown == 0.0 {
        sfx.play(Effect::Hurt);
        *cooldown = 0.4;
    }
}

fn play(
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    mut bank: ResMut<Bank>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    for cue in sfx.0.drain(..) {
        let handle = match cue {
            Cue::Effect(e) => {
                bank.turn = bank.turn.wrapping_add(1);
                let variant = bank.turn % VARIANTS;
                bank.effects
                    .entry((e, variant))
                    .or_insert_with(|| sources.add(source(&effect(e, Seed(variant)))))
                    .clone()
            }
            Cue::Voice(species, words) => {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                sources.add(source(&voice(species, &words)))
            }
        };
        commands.spawn((AudioPlayer(handle), PlaybackSettings::DESPAWN));
    }
}
