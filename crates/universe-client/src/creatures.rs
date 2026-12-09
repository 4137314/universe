//! Alien wildlife: each planet has a few species that wander the surface,
//! stop to look at the player, and talk in their own language (`E`).

use bevy::prelude::*;
use universe_core::Seed;
use universe_procgen::creature::{Model, alien};
use universe_procgen::language::{Knowledge, Language};
use universe_procgen::physics::ground_below;
use universe_procgen::society::Society;
use universe_render::{InWorld, WorldLoad};
use universe_render::{Quality, WorldCamera, WorldGen};

use crate::audio::Sfx;
use crate::combat::Dead;
use crate::dialogue::{Dialogue, Politics};
use crate::keymap::{Action, Keymap};
use crate::models::{Gait, animate, spawn_model};
use crate::player::{Player, eye};
use crate::settings_ui::ConsoleOpen;

/// Species per planet.
const SPECIES: usize = 3;
/// Aliens spawn in this ring around the player...
const SPAWN_RING: (f32, f32) = (24.0, 56.0);
/// ...and are removed beyond this distance.
const DESPAWN: f32 = 110.0;
/// They stop and watch the player inside this distance.
const CURIOUS: f32 = 7.0;
/// Hostile aliens hunt the player inside this distance...
const HUNT: f32 = 28.0;
/// ...and strike from this close.
pub(crate) const STRIKE: f32 = 1.5;
/// The player can talk to an alien this close.
const TALK: f32 = 5.0;
/// How long a speech line stays on screen, in seconds.
const SPEECH_SECS: f32 = 5.0;

/// A planet's species: seed, model and language.
#[derive(Resource)]
pub(crate) struct Species(pub(crate) Vec<(Seed, Model, Language, String)>);

#[derive(Component)]
pub(crate) struct Alien {
    pub(crate) species: usize,
    /// Hit points; dies at zero.
    pub(crate) health: f32,
    target: Vec2,
    speed: f32,
    rng: u64,
    /// Vertical speed while falling (negative is down).
    fall: f32,
}

/// Words the player has heard, per language.
#[derive(Resource, Default)]
pub struct Lexicon(pub Knowledge);

#[derive(Component)]
struct Speech {
    left: f32,
}

#[derive(Debug, Default)]
pub struct CreaturesPlugin;

impl Plugin for CreaturesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Lexicon>()
            .add_systems(WorldLoad, (setup_species, spawn_speech))
            .add_systems(
                Update,
                (
                    populate,
                    wander,
                    talk.run_if(not(resource_exists::<ConsoleOpen>))
                        .run_if(not(resource_exists::<Dialogue>)),
                    fade_speech,
                    animate,
                )
                    .in_set(InWorld),
            );
    }
}

fn setup_species(mut commands: Commands, world: Res<WorldGen>) {
    let species: Vec<(Seed, Model, Language, String)> = (0..SPECIES)
        .map(|i| {
            let seed = world
                .world
                .seed
                .derive("species")
                .derive_coords([i as i32, 0, 0]);
            let (_, model) = alien(seed);
            let language = Language::generate(seed);
            // A species calls itself by its word for "home", capitalised.
            let home = language.word(universe_procgen::language::Concept::Home);
            let name = home[..1].to_uppercase() + &home[1..];
            (seed, model, language, name)
        })
        .collect();
    let names: Vec<String> = species
        .iter()
        .map(|(_, _, _, name): &(Seed, Model, Language, String)| name.clone())
        .collect();
    commands.insert_resource(Politics(Society::generate(
        world.world.seed.derive("society"),
        &names,
    )));
    commands.insert_resource(Species(species));
}

fn spawn_speech(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: px(72),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Text::default(),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::srgb(0.75, 1.0, 0.6)),
        TextLayout::justify(Justify::Center),
        Speech { left: 0.0 },
    ));
}

fn next(rng: &mut u64) -> f32 {
    *rng = universe_core::splitmix64(*rng);
    (*rng >> 40) as f32 / (1u64 << 24) as f32
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn populate(
    mut commands: Commands,
    world: Res<WorldGen>,
    species: Res<Species>,
    quality: Res<Quality>,
    player: Single<&Player>,
    aliens: Query<(Entity, &Transform), With<Alien>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut rng: Local<u64>,
) {
    let me = Vec2::new(player.body.pos[0] as f32, player.body.pos[2] as f32);
    let mut alive = 0;
    for (entity, transform) in &aliens {
        // Too far, or fell into the void.
        if transform.translation.xz().distance(me) > DESPAWN || transform.translation.y < -128.0 {
            commands.entity(entity).despawn();
        } else {
            alive += 1;
        }
    }
    let wanted = match *quality {
        Quality::Low => 4,
        Quality::Medium => 8,
        Quality::High | Quality::Ultra => 12,
    };
    if alive >= wanted {
        return;
    }
    if *rng == 0 {
        *rng = world.world.seed.derive("wildlife").0 | 1;
    }
    let angle = next(&mut rng) * std::f32::consts::TAU;
    let dist = SPAWN_RING.0 + next(&mut rng) * (SPAWN_RING.1 - SPAWN_RING.0);
    let at = me + Vec2::from_angle(angle) * dist;
    let (x, z) = (at.x.floor() as i32, at.y.floor() as i32);
    let w = &world.world;
    if w.in_city(x, z) {
        return; // Wildlife keeps to the wilds.
    }
    let s = (next(&mut rng) * SPECIES as f32) as usize % SPECIES;
    let (_, model, _, _) = &species.0[s];
    let feet = (w.surface_at(x, z) + 1) as f32;
    let root = commands
        .spawn((
            Transform::from_xyz(at.x, feet, at.y),
            Visibility::default(),
            Alien {
                species: s,
                target: at,
                speed: model.speed,
                health: 100.0,
                rng: *rng,
                fall: 0.0,
            },
        ))
        .id();
    spawn_model(&mut commands, root, model, &mut meshes, &mut materials);
}

/// The floor under a point, counting the player's edits; `None` if over a pit.
fn floor_at(world: &WorldGen, x: i32, y: f32, z: i32) -> Option<f32> {
    ground_below(x, f64::from(y), z, 48, |x, y, z| {
        world.voxel(x, y, z).is_solid()
    })
    .map(|g| g as f32)
}

fn wander(
    time: Res<Time>,
    world: Res<WorldGen>,
    politics: Option<Res<Politics>>,
    player: Single<&Player>,
    mut aliens: Query<(&mut Alien, &mut Transform, &mut Gait), Without<Dead>>,
) {
    let dt = time.delta_secs().min(0.1);
    let me = Vec2::new(player.body.pos[0] as f32, player.body.pos[2] as f32);
    for (mut alien, mut transform, mut gait) in &mut aliens {
        let here = transform.translation.xz();
        let to_player = me - here;
        let hunting = politics
            .as_ref()
            .is_some_and(|p| p.0.hostile(alien.species))
            && to_player.length() < HUNT;
        let curious = !hunting && to_player.length() < CURIOUS;
        if here.distance(alien.target) < 0.5 {
            let a = next(&mut alien.rng) * std::f32::consts::TAU;
            alien.target = here + Vec2::from_angle(a) * (4.0 + next(&mut alien.rng) * 10.0);
        }
        let heading = if curious || hunting {
            to_player
        } else {
            alien.target - here
        };
        // Hunters close in to striking distance; the curious stop and stare.
        let moving = if hunting {
            to_player.length() > STRIKE
        } else {
            !curious
        };
        if moving {
            let step = heading.normalize_or_zero() * alien.speed * dt;
            let next_pos = here + step;
            let (x, z) = (next_pos.x.floor() as i32, next_pos.y.floor() as i32);
            // Look for the floor from one voxel up, so a one-voxel step is found.
            let ahead = floor_at(&world, x, transform.translation.y + 1.05, z);
            // Wildlife steps up at most one voxel; anything taller turns it.
            let blocked = ahead.is_none_or(|g| g - transform.translation.y > 1.1);
            if blocked || world.world.in_city(x, z) {
                alien.target = here - heading;
            } else {
                transform.translation.x = next_pos.x;
                transform.translation.z = next_pos.y;
                gait.phase += step.length() / 1.6;
            }
        }
        // Gravity: whatever is under the feet now, edits included.
        let p = transform.translation;
        let floor = floor_at(&world, p.x.floor() as i32, p.y, p.z.floor() as i32);
        let y = &mut transform.translation.y;
        match floor {
            Some(g) if *y <= g + 0.01 => {
                alien.fall = 0.0;
                // Glide up small steps instead of snapping.
                *y += (g - *y) * (12.0 * dt).min(1.0);
            }
            _ => {
                alien.fall -= world.world.planet.gravity * dt;
                *y += alien.fall * dt;
                if let Some(g) = floor
                    && *y < g
                {
                    *y = g;
                    alien.fall = 0.0;
                }
            }
        }
        gait.stride += ((if moving { 1.0 } else { 0.0 }) - gait.stride) * (6.0 * dt).min(1.0);
        if heading != Vec2::ZERO {
            // Models face -Z; turn smoothly towards the heading.
            let yaw = (-heading.x).atan2(-heading.y);
            let target = Quat::from_rotation_y(yaw);
            transform.rotation = transform.rotation.slerp(target, (5.0 * dt).min(1.0));
        }
    }
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn talk(
    mut commands: Commands,
    mut sfx: ResMut<Sfx>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<Keymap>,
    species: Res<Species>,
    camera: Single<&Transform, (With<WorldCamera>, Without<Alien>)>,
    player: Single<&Player>,
    mut aliens: Query<(&mut Alien, &Transform), Without<Dead>>,
    mut lexicon: ResMut<Lexicon>,
    mut speech: Single<(&mut Text, &mut Speech)>,
    session: Res<crate::session::Session>,
) {
    // Alone: the creatures here are animals, with nothing to say.
    if !keys.just_pressed(map.key(Action::Talk)) || !session.people() {
        return;
    }
    let origin = eye(&player.body);
    let forward = camera.forward().as_vec3();
    // The alien nearest the crosshair ray, within reach.
    let best = aliens
        .iter_mut()
        .filter_map(|(alien, t)| {
            let centre = t.translation + Vec3::Y * 0.8;
            let along = (centre - origin).dot(forward);
            let off = (origin + forward * along).distance(centre);
            (along > 0.0 && along < TALK && off < 1.2).then_some((alien, along))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((mut alien, _)) = best else {
        return;
    };
    let (seed, _, language, name) = &species.0[alien.species];
    let roll = universe_core::splitmix64(alien.rng);
    alien.rng = roll;
    let sentence = Language::utterance(roll);
    let line = lexicon.0.hear(seed.0, language, sentence);
    sfx.say(seed.0, &line);
    let known = lexicon.0.progress(seed.0) * 100.0;
    let (text, state) = &mut *speech;
    text.0 = format!("{name}: \"{line}\"   [{known:.0}% deciphered]");
    state.left = SPEECH_SECS;
    commands.insert_resource(Dialogue {
        faction: alien.species,
        language: seed.0,
        line,
        offer: None,
        message: String::new(),
        roll,
    });
}

fn fade_speech(time: Res<Time>, mut speech: Single<(&mut Text, &mut Speech)>) {
    let (text, state) = &mut *speech;
    if state.left > 0.0 {
        state.left -= time.delta_secs();
        if state.left <= 0.0 {
            text.0.clear();
        }
    }
}
