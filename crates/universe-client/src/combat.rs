//! Shooting and being hurt.
//!
//! With a weapon selected, `LMB` fires it: slugs fly real ballistic paths
//! through the planet's air (see `universe_procgen::ballistics`), beams go
//! straight. Chemical guns use cartridges, electric ones suit energy. Hostile
//! aliens strike back at close range. Every kill is a deed the factions
//! remember: murder earns bounties, contracted killings pay.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use universe_procgen::anim::Action;
use universe_procgen::ballistics::{Impact, Kind, Sphere, Weapon, damage, fire};
use universe_procgen::craft::Item;
use universe_procgen::society::{Deed, Job, Society};
use universe_procgen::sound::Effect;
use universe_render::{InWorld, WorldCamera, WorldGen};

use crate::audio::Sfx;
use crate::character::{OneShot, OneShots};
use crate::crafting::CraftingOpen;
use crate::creatures::{Alien, STRIKE, Species};
use crate::dialogue::{Dialogue, Jobs, News, Politics};
use crate::inventory::Inventory;
use crate::inventory::SLOTS;
use crate::knowledge::Memory;
use crate::models::Gait;
use crate::moves::Moves;
use crate::player::{Player, Recoil, eye};
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;
use universe_procgen::knowledge::ActionKind;
use universe_procgen::moves::{MoveId, MoveTable, blow, can_fire, hitstop_for, perfect};

/// Longest shot followed, m.
const RANGE: f32 = 250.0;
/// How long a tracer stays visible, s.
const TRACER: f32 = 0.12;

/// Seconds a body lies before it is cleared away.
const CORPSE: f32 = 8.0;

/// A killed alien: falls, lies still, then goes.
#[derive(Component, Debug)]
pub struct Dead(f32);

fn clear_corpses(mut commands: Commands, time: Res<Time>, mut dead: Query<(Entity, &mut Dead)>) {
    for (entity, mut left) in &mut dead {
        left.0 -= time.delta_secs();
        if left.0 <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// Recent shot paths, drawn as tracers.
#[derive(Resource, Debug, Default)]
struct Tracers(Vec<(Vec<Vec3>, f32)>);

#[derive(Debug, Default)]
pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tracers>()
            .init_resource::<HitMarker>()
            .init_resource::<Hitstop>()
            .init_resource::<Magazines>()
            .add_systems(Startup, spawn_marker)
            .add_systems(
                Update,
                (
                    shoot
                        .run_if(not(resource_exists::<ConsoleOpen>))
                        .run_if(not(resource_exists::<CraftingOpen>))
                        .run_if(not(resource_exists::<Dialogue>)),
                    blows,
                    melee,
                    handle_weapons,
                    thaw,
                    draw_tracers,
                    fade_marker,
                    clear_corpses,
                )
                    .in_set(InWorld),
            );
    }
}

/// Where a shot's consequences go.
#[derive(bevy::ecs::system::SystemParam)]
struct Outcome<'w> {
    jobs: ResMut<'w, Jobs>,
    news: ResMut<'w, News>,
    tracers: ResMut<'w, Tracers>,
    sfx: ResMut<'w, Sfx>,
    recoil: ResMut<'w, Recoil>,
    marker: ResMut<'w, HitMarker>,
    shots: ResMut<'w, OneShots>,
}

#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn shoot(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cursor: Single<&CursorOptions>,
    camera: Single<&Transform, With<WorldCamera>>,
    player: Single<&Player>,
    world: Res<WorldGen>,
    species: Res<Species>,
    inventory: Res<Inventory>,
    mut vitals: ResMut<Vitals>,
    mut aliens: Query<(Entity, &mut Alien, &Transform, &mut Gait), Without<Dead>>,
    mut politics: Option<ResMut<Politics>>,
    mut out: Outcome,
    mut cooldown: Local<f32>,
    (mut mags, moves): (ResMut<Magazines>, Res<Moves>),
) {
    let Outcome {
        jobs,
        news,
        tracers,
        sfx,
        recoil: kick,
        marker,
        shots,
    } = &mut out;
    *cooldown = (*cooldown - time.delta_secs()).max(0.0);
    let Some(Some(Item::Weapon(arm))) = inventory.hotbar.get(inventory.selected).copied() else {
        return;
    };
    if cursor.grab_mode == CursorGrabMode::None || !mouse.pressed(MouseButton::Left) {
        return;
    }
    let weapon = arm.weapon();
    let slot = inventory.selected;
    let loaded = mags.rounds[slot].unwrap_or(weapon.magazine);
    let busy = matches!(
        moves.current(),
        Some(MoveId::Reload | MoveId::Holster | MoveId::Draw)
    );
    if !can_fire(loaded, weapon.magazine, *cooldown, busy) {
        if loaded == 0 && !busy {
            news.post(&["magazine empty: R to reload".to_owned()]);
            *cooldown = 0.5;
        }
        return;
    }
    if weapon.magazine > 0 {
        mags.rounds[slot] = Some(loaded - 1);
    }
    if !vitals.spend(weapon.energy_cost) {
        news.post(&["suit energy too low to fire".to_owned()]);
        *cooldown = 0.5;
        return;
    }
    *cooldown = weapon.cycle;
    kick.0 += recoil(weapon);
    shots.0.push(OneShot::Fire);
    sfx.play(if weapon.needs_ammo {
        Effect::Gunshot
    } else {
        Effect::Discharge
    });
    let origin = eye(&player.body);
    let dir = camera.forward().as_vec3();
    let list: Vec<(Entity, Sphere)> = aliens
        .iter()
        .map(|(e, a, t, _)| {
            let h = species.0[a.species].1.height;
            let centre = t.translation + Vec3::Y * h * 0.5;
            (
                e,
                Sphere {
                    centre: centre.to_array(),
                    radius: (h * 0.35).max(0.4),
                },
            )
        })
        .collect();
    let spheres: Vec<Sphere> = list.iter().map(|(_, s)| *s).collect();
    let planet = &world.world.planet;
    let fired = fire(
        weapon,
        // From just below the eye, so the tracer is visible.
        (origin - Vec3::Y * 0.15).to_array(),
        dir.to_array(),
        RANGE,
        planet.gravity,
        planet.kind.air_density(),
        &spheres,
        |x, y, z| world.voxel(x, y, z).is_solid(),
    );
    tracers.0.push((
        fired.path.iter().map(|p| Vec3::from_array(*p)).collect(),
        TRACER,
    ));
    let Some(Impact::Target { index, energy, .. }) = fired.impact else {
        return;
    };
    let entity = list[index].0;
    let Ok((_, mut alien, _, mut gait)) = aliens.get_mut(entity) else {
        return;
    };
    alien.health -= damage(energy);
    marker.time = MARKER_TIME;
    marker.kill = alien.health <= 0.0;
    if alien.health > 0.0 {
        gait.action = Action::Hit(0.0);
        return;
    }
    let faction = alien.species;
    gait.action = Action::Die(0.0);
    gait.stride = 0.0;
    commands.entity(entity).insert(Dead(CORPSE));
    if let Some(politics) = politics.as_mut() {
        killed(&mut politics.0, faction, jobs, news);
    }
}

/// How long a hit marker shows, seconds.
const MARKER_TIME: f32 = 0.25;

/// A confirmed hit: an X over the crosshair, red on a kill.
#[derive(Resource, Debug, Default)]
pub struct HitMarker {
    time: f32,
    kill: bool,
}

#[derive(Component)]
struct Marker;

fn spawn_marker(mut commands: Commands) {
    commands.spawn((
        Marker,
        Text::new("X"),
        TextFont {
            font_size: bevy::text::FontSize::Px(22.0),
            ..default()
        },
        TextColor(Color::NONE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            margin: UiRect::new(Val::Px(-7.0), Val::Auto, Val::Px(-14.0), Val::Auto),
            ..default()
        },
    ));
}

/// Fades the hit marker out.
fn fade_marker(
    time: Res<Time>,
    mut marker: ResMut<HitMarker>,
    mut text: Single<&mut TextColor, With<Marker>>,
) {
    if marker.time <= 0.0 {
        if text.0 != Color::NONE {
            text.0 = Color::NONE;
        }
        return;
    }
    marker.time -= time.delta_secs();
    let a = (marker.time / MARKER_TIME).clamp(0.0, 1.0);
    text.0 = if marker.kill {
        Color::srgba(1.0, 0.25, 0.2, a)
    } else {
        Color::srgba(1.0, 1.0, 1.0, a)
    };
}

/// Upward view kick of a shot, radians: from the slug's momentum (what the
/// shooter's hands absorb), a fixed twitch for a beam.
fn recoil(weapon: &Weapon) -> f32 {
    match weapon.kind {
        Kind::Slug { mass, velocity, .. } => (0.008 * mass * velocity).min(0.12),
        Kind::Beam { .. } => 0.004,
    }
}

/// Records a kill: paid if a contract covered it, a crime otherwise.
fn killed(society: &mut Society, faction: usize, jobs: &mut Jobs, news: &mut News) {
    // A contract on this faction turns the killing into paid work.
    let contract = jobs
        .0
        .iter()
        .position(|j| matches!(j, Job::Eliminate { target, .. } if *target == faction));
    let mut lines = match contract {
        Some(i) => {
            let job = jobs.0.remove(i);
            society.credits += job.reward();
            let mut l = society.deed(Deed::Assassination {
                client: job.faction(),
                target: faction,
            });
            l.push(format!("contract done: {:.0} cr", job.reward()));
            l
        }
        None => society.deed(Deed::Kill { faction }),
    };
    if lines.is_empty() {
        lines.push(format!(
            "you killed one of the {}",
            society.factions[faction].name
        ));
    }
    news.post(&lines);
}

/// A hostile alien's blow in progress: wind-up, then the hit lands.
#[derive(Component, Debug)]
struct Blow {
    /// Seconds of wind-up left; at 0 the blow lands.
    left: f32,
    damage: f32,
    /// Seconds before the next wind-up.
    rest: f32,
    /// Blows thrown, for the jitter of the next.
    count: u64,
}

/// Hostile aliens, with any blow they are throwing.
type Strikers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Alien,
        &'static Transform,
        &'static mut Gait,
        Option<&'static mut Blow>,
    ),
    Without<Dead>,
>;

/// Seconds an alien rests between blows.
const BLOW_REST: f32 = 0.6;

/// Hostile aliens within reach wind up and strike; a dodge's invulnerable
/// frames avoid the blow, and one started just in time reads it (perfect).
#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn blows(
    mut commands: Commands,
    time: Res<Time>,
    politics: Option<Res<Politics>>,
    player: Single<&Player>,
    species: Res<Species>,
    mut aliens: Strikers,
    (mut vitals, mut moves, mut hitstop): (ResMut<Vitals>, ResMut<Moves>, ResMut<Hitstop>),
    (mut memory, mut news, session): (ResMut<Memory>, ResMut<News>, Res<crate::session::Session>),
) {
    let dt = time.delta_secs();
    let Some(politics) = politics else { return };
    let me = Vec3::new(
        player.body.pos[0] as f32,
        player.body.pos[1] as f32,
        player.body.pos[2] as f32,
    );
    let forward = Quat::from_rotation_y(player.yaw) * Vec3::NEG_Z;
    for (entity, alien, transform, mut gait, pending) in &mut aliens {
        let near =
            politics.0.hostile(alien.species) && transform.translation.distance(me) < STRIKE + 0.6;
        let size = (species.0[alien.species].1.height / 1.7).clamp(0.5, 2.0);
        let Some(mut b) = pending else {
            if near {
                let next = blow(entity.to_bits(), size);
                gait.action = Action::Attack(0.0);
                commands.entity(entity).insert(Blow {
                    left: next.windup,
                    damage: next.damage,
                    rest: 0.0,
                    count: 1,
                });
            }
            continue;
        };
        if !near {
            commands.entity(entity).remove::<Blow>();
            continue;
        }
        if b.rest > 0.0 {
            b.rest -= dt;
            if b.rest <= 0.0 {
                let next = blow(entity.to_bits() ^ b.count, size);
                (b.left, b.damage, b.count) = (next.windup, next.damage, b.count + 1);
                gait.action = Action::Attack(0.0);
            }
            continue;
        }
        b.left -= dt;
        if b.left > 0.0 {
            continue;
        }
        b.rest = BLOW_REST;
        let from_behind = (transform.translation - me).dot(forward) < 0.0;
        if moves.invulnerable {
            // A dodge begun right as the blow fell: the body read the wind-up.
            if perfect_dodge(&moves) {
                hitstop.left = hitstop_for(b.damage);
                crate::knowledge::learn(
                    &mut memory,
                    &mut news,
                    session.origin(),
                    ActionKind::Move,
                    "dodge_under_attack",
                );
            }
            continue;
        }
        vitals.hurt(b.damage);
        let dead = vitals.dead();
        moves
            .state
            .react(MoveTable::embedded(), b.damage, from_behind, dead);
    }
}

/// Whether the running dodge began within the perfect window.
fn perfect_dodge(moves: &Moves) -> bool {
    moves
        .state
        .current
        .is_some_and(|(_, elapsed)| perfect(elapsed))
}

/// The player's melee blows land on the nearest alien in front within reach.
#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
fn melee(
    mut commands: Commands,
    moves: Res<Moves>,
    player: Single<&Player>,
    species: Res<Species>,
    mut aliens: Query<(Entity, &mut Alien, &Transform, &mut Gait), Without<Dead>>,
    mut politics: Option<ResMut<Politics>>,
    (mut jobs, mut news, mut marker, mut hitstop): (
        ResMut<Jobs>,
        ResMut<News>,
        ResMut<HitMarker>,
        ResMut<Hitstop>,
    ),
) {
    let Some(hit) = moves.hit else { return };
    let me = Vec3::new(
        player.body.pos[0] as f32,
        player.body.pos[1] as f32,
        player.body.pos[2] as f32,
    );
    let forward = Quat::from_rotation_y(player.yaw) * Vec3::NEG_Z;
    let target = aliens
        .iter()
        .filter_map(|(e, a, t, _)| {
            let to = t.translation - me;
            let flat = Vec3::new(to.x, 0.0, to.z);
            let radius = (species.0[a.species].1.height * 0.35).max(0.4);
            let d = flat.length();
            (d <= hit.reach + radius && flat.normalize_or_zero().dot(forward) >= 0.5)
                .then_some((e, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((entity, _)) = target else { return };
    let Ok((_, mut alien, _, mut gait)) = aliens.get_mut(entity) else {
        return;
    };
    hitstop.left = hitstop_for(hit.damage);
    alien.health -= hit.damage;
    marker.time = MARKER_TIME;
    marker.kill = alien.health <= 0.0;
    if alien.health > 0.0 {
        gait.action = Action::Hit(0.0);
        return;
    }
    let faction = alien.species;
    gait.action = Action::Die(0.0);
    gait.stride = 0.0;
    commands.entity(entity).insert(Dead(CORPSE));
    if let Some(politics) = politics.as_mut() {
        killed(&mut politics.0, faction, &mut jobs, &mut news);
    }
}

/// Bodies freeze for a few hundredths of a second when a blow lands.
#[derive(Resource, Debug, Default)]
pub struct Hitstop {
    /// Seconds of freeze left.
    pub left: f32,
}

fn thaw(time: Res<Time>, mut hitstop: ResMut<Hitstop>) {
    if hitstop.left > 0.0 {
        hitstop.left = (hitstop.left - time.delta_secs()).max(0.0);
    }
}

/// Rounds loaded per hotbar slot (`None` until first used: full) and the
/// weapon swap in progress.
#[derive(Resource, Debug, Default)]
pub struct Magazines {
    rounds: [Option<u16>; SLOTS],
    last_slot: usize,
    draw_next: bool,
}

/// Reloading from the cargo, and holstering then drawing on a slot change.
fn handle_weapons(
    mut inventory: ResMut<Inventory>,
    mut mags: ResMut<Magazines>,
    mut moves: ResMut<Moves>,
    mut news: ResMut<News>,
) {
    let table = MoveTable::embedded();
    let slot = inventory.selected;
    if slot != mags.last_slot {
        mags.last_slot = slot;
        if matches!(inventory.hotbar.get(slot), Some(Some(Item::Weapon(_)))) {
            moves.state.force(table, MoveId::Holster);
            mags.draw_next = true;
        }
    } else if mags.draw_next && moves.current().is_none() {
        mags.draw_next = false;
        moves.state.force(table, MoveId::Draw);
    }
    if moves.started != Some(MoveId::Reload) {
        return;
    }
    let Some(Some(Item::Weapon(arm))) = inventory.hotbar.get(slot).copied() else {
        moves.state.current = None;
        return;
    };
    let weapon = arm.weapon();
    let loaded = mags.rounds[slot].unwrap_or(weapon.magazine);
    let mut added = 0;
    while weapon.needs_ammo && loaded + added < weapon.magazine && inventory.cargo.take(Item::Ammo)
    {
        added += 1;
    }
    if added == 0 {
        // Nothing to put in: the hands stay free.
        moves.state.current = None;
        if weapon.needs_ammo && loaded < weapon.magazine {
            news.post(&["no cartridges to reload (furnace: 20 per batch)".to_owned()]);
        }
        return;
    }
    mags.rounds[slot] = Some(loaded + added);
    inventory.refresh_hotbar();
}

fn draw_tracers(time: Res<Time>, mut tracers: ResMut<Tracers>, mut gizmos: Gizmos) {
    let dt = time.delta_secs();
    tracers.0.retain_mut(|(_, left)| {
        *left -= dt;
        *left > 0.0
    });
    for (path, left) in &tracers.0 {
        let alpha = (left / TRACER).clamp(0.0, 1.0);
        gizmos.linestrip(path.iter().copied(), Color::srgba(1.0, 0.85, 0.4, alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_core::Seed;

    fn society() -> Society {
        Society::generate(Seed(3), &["Ix".into(), "Vash".into(), "Zel".into()])
    }

    #[test]
    fn a_contracted_kill_pays_and_closes_the_contract() {
        let mut s = society();
        let credits = s.credits;
        let mut jobs = Jobs(vec![Job::Eliminate {
            faction: 0,
            target: 2,
            reward: 300.0,
        }]);
        let mut news = News::default();
        killed(&mut s, 2, &mut jobs, &mut news);
        assert!(jobs.0.is_empty());
        assert!((s.credits - credits - 300.0).abs() < 1e-3);
        assert!(news.text.contains("contract done"));
    }

    #[test]
    fn recoil_follows_momentum() {
        use universe_procgen::ballistics::{COILGUN, LASER, PISTOL, RIFLE};
        assert!(recoil(&RIFLE) > recoil(&PISTOL));
        assert!(recoil(&COILGUN) > recoil(&RIFLE));
        assert!(recoil(&COILGUN) <= 0.12 && recoil(&LASER) < recoil(&PISTOL));
    }

    #[test]
    fn an_uncontracted_kill_is_murder() {
        let mut s = society();
        let mut jobs = Jobs(Vec::new());
        let mut news = News::default();
        killed(&mut s, 1, &mut jobs, &mut news);
        assert!(s.bounty[1] > 0.0, "a bounty is posted");
        assert!(s.standing[1] < 0.0);
    }
}
