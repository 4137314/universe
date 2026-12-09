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
use crate::models::Gait;
use crate::player::{Player, Recoil, eye};
use crate::settings_ui::ConsoleOpen;
use crate::vitals::Vitals;

/// Longest shot followed, m.
/// Seconds between the player's flinches while being struck.
const FLINCH_EVERY: f32 = 0.9;
const RANGE: f32 = 250.0;
/// Damage per second of an alien's strikes.
const STRIKE_DPS: f32 = 14.0;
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
            .add_systems(Startup, spawn_marker)
            .add_systems(
                Update,
                (
                    shoot
                        .run_if(not(resource_exists::<ConsoleOpen>))
                        .run_if(not(resource_exists::<CraftingOpen>))
                        .run_if(not(resource_exists::<Dialogue>)),
                    strike,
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
    mut inventory: ResMut<Inventory>,
    mut vitals: ResMut<Vitals>,
    mut aliens: Query<(Entity, &mut Alien, &Transform, &mut Gait), Without<Dead>>,
    mut politics: Option<ResMut<Politics>>,
    mut out: Outcome,
    mut cooldown: Local<f32>,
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
    if cursor.grab_mode == CursorGrabMode::None
        || !mouse.pressed(MouseButton::Left)
        || *cooldown > 0.0
    {
        return;
    }
    let weapon = arm.weapon();
    if weapon.needs_ammo {
        if !inventory.cargo.take(Item::Ammo) {
            news.post(&["out of cartridges (furnace: 20 per batch)".to_owned()]);
            *cooldown = 0.5;
            return;
        }
        inventory.refresh_hotbar();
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
    let shot = fire(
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
        shot.path.iter().map(|p| Vec3::from_array(*p)).collect(),
        TRACER,
    ));
    let Some(Impact::Target { index, energy, .. }) = shot.impact else {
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

/// Hostile aliens within reach hurt the player.
fn strike(
    time: Res<Time>,
    politics: Option<Res<Politics>>,
    player: Single<&Player>,
    mut aliens: Query<(&Alien, &Transform, &mut Gait), Without<Dead>>,
    mut vitals: ResMut<Vitals>,
    mut shots: ResMut<OneShots>,
    mut flinch: Local<f32>,
) {
    *flinch = (*flinch - time.delta_secs()).max(0.0);
    let Some(politics) = politics else { return };
    let me = Vec3::new(
        player.body.pos[0] as f32,
        player.body.pos[1] as f32,
        player.body.pos[2] as f32,
    );
    let mut attackers: u16 = 0;
    let mut from_behind = false;
    let forward = Quat::from_rotation_y(player.yaw) * Vec3::NEG_Z;
    for (alien, transform, mut gait) in &mut aliens {
        if politics.0.hostile(alien.species) && transform.translation.distance(me) < STRIKE + 0.6 {
            attackers += 1;
            from_behind |= (transform.translation - me).dot(forward) < 0.0;
            // Each blow is a visible lunge, one after another.
            if gait.action == Action::Move {
                gait.action = Action::Attack(0.0);
            }
        }
    }
    if attackers > 0 {
        vitals.hurt(STRIKE_DPS * f32::from(attackers) * time.delta_secs());
        if *flinch <= 0.0 {
            *flinch = FLINCH_EVERY;
            shots.0.push(if from_behind {
                OneShot::HitBack
            } else {
                OneShot::HitFront
            });
        }
    }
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
