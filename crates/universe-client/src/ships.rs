//! Ships and the possessions that travel with the player.
//!
//! A nuclear thermal shuttle (see `universe_procgen::astro`) is bought from a
//! friendly faction, parks on the ground and splits water or ice nearby into
//! hydrogen with its reactor. Boarding it (`B`) lists the planets of the
//! system with the Δv and propellant each trip needs; launching saves this
//! world and lands in the destination's, with cargo, credits and ship.

use serde::{Deserialize, Serialize};
use universe_procgen::astro::{SHUTTLE, Trip};
use universe_procgen::society::Rank;

/// Price of a shuttle, credits.
pub const SHUTTLE_PRICE: f32 = 4_000.0;

/// A ship the player owns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnedShip {
    pub name: String,
    /// Saved world it is parked on.
    pub world: String,
    /// Parking spot (body centre); `None` until placed beside the player.
    pub pos: Option<[f64; 3]>,
    /// Hydrogen aboard, kg (mining scale).
    pub hydrogen: f64,
}

/// Everything the player owns besides cargo.
#[derive(bevy::prelude::Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Possessions {
    pub ships: Vec<OwnedShip>,
}

/// Why a shuttle cannot be bought.
pub fn can_buy(rank: Rank, credits: f32) -> Result<(), &'static str> {
    if rank < Rank::Friendly {
        Err("they only sell ships to friends")
    } else if credits < SHUTTLE_PRICE {
        Err("you cannot afford a shuttle")
    } else {
        Ok(())
    }
}

/// Why a shuttle cannot be bought in a world of this generation: after the
/// apocalypse (generation 2) nobody builds ships; you repair your own.
pub fn can_buy_in(generation: u8, rank: Rank, credits: f32) -> Result<(), &'static str> {
    if generation >= 2 {
        return Err("nobody builds ships any more: repair your own");
    }
    can_buy(rank, credits)
}

/// A world first reached by ship: the departing state without its factions
/// or the wreck left behind.
#[must_use]
pub fn fresh_destination(from: &crate::save::WorldState) -> crate::save::WorldState {
    let mut fresh = from.clone();
    fresh.society = None;
    fresh.wreck = None;
    fresh.scenario = None;
    fresh
}

/// Whether a ship has the hydrogen for a trip.
pub fn launch_check(ship: &OwnedShip, trip: &Trip) -> Result<(), String> {
    let missing = trip.propellant - ship.hydrogen;
    if missing > 0.0 {
        Err(format!("{missing:.0} kg of hydrogen short"))
    } else {
        Ok(())
    }
}

/// The saved-world name of a planet reached from `world`: worlds of one
/// system share the base name; `None` is the home world itself.
#[must_use]
pub fn destination_name(world: &str, planet: Option<&str>) -> String {
    let base = world.split(" - ").next().unwrap_or(world);
    match planet {
        Some(p) => format!("{base} - {p}"),
        None => base.to_owned(),
    }
}

/// Electrolysis while parked by water, for `dt` seconds.
pub fn refuel(ship: &mut OwnedShip, dt: f64) {
    ship.hydrogen = (ship.hydrogen + SHUTTLE.electrolyse(dt)).min(SHUTTLE.tank);
}

/// What a survivor brings to another world: body, kit, belongings and mind.
pub(crate) fn carry_over(state: &mut crate::save::WorldState, from: &crate::save::WorldState) {
    state.player.clone_from(&from.player);
    state.inventory.clone_from(&from.inventory);
    state.possessions.clone_from(&from.possessions);
    state.lexicon.clone_from(&from.lexicon);
    state.knowledge.clone_from(&from.knowledge);
    state.helmet = from.helmet;
    state.generation = from.generation;
    state.wrist = from.wrist;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrivals_leave_the_wreck_behind() {
        let mut from = crate::save::tests::state("here", 1);
        from.wreck = Some(crate::wreck::SavedWreck {
            wreck: universe_procgen::wreck::Wreck::generate(universe_core::Seed(1)),
            pos: [0.0; 3],
        });
        from.scenario = Some(universe_procgen::scenario::Scenario::Alone);
        let fresh = fresh_destination(&from);
        assert_eq!(fresh.wreck, None);
        assert_eq!(fresh.scenario, None, "a new planet draws its own scenario");
    }

    #[test]
    fn new_worlds_sell_no_ships() {
        assert!(can_buy_in(1, Rank::Friendly, SHUTTLE_PRICE).is_ok());
        assert!(can_buy_in(2, Rank::Allied, 1e9).is_err());
    }

    #[test]
    fn arrivals_keep_their_mind() {
        use crate::knowledge::Helmet;
        use universe_procgen::knowledge::{Graph, Mind};
        let mind = Mind::starting(Graph::embedded(), universe_core::Seed(4));
        let mut from = crate::save::tests::state("here", 1);
        from.knowledge = Some(mind.clone());
        from.helmet = Helmet::Cracked;
        from.generation = 2;
        from.wrist = true;
        let mut there = crate::save::tests::state("there", 2);
        there.knowledge = None;
        carry_over(&mut there, &from);
        assert_eq!(there.knowledge, Some(mind));
        assert_eq!(there.helmet, Helmet::Cracked);
        assert_eq!(there.generation, 2);
        assert!(there.wrist);
    }

    fn ship(hydrogen: f64) -> OwnedShip {
        OwnedShip {
            name: "Kestrel".into(),
            world: "home".into(),
            pos: None,
            hydrogen,
        }
    }

    #[test]
    fn only_friends_sell_ships_and_only_for_cash() {
        assert!(can_buy(Rank::Friendly, SHUTTLE_PRICE).is_ok());
        assert!(can_buy(Rank::Honoured, SHUTTLE_PRICE + 1.0).is_ok());
        assert!(can_buy(Rank::Neutral, 1e9).is_err());
        assert!(can_buy(Rank::Allied, SHUTTLE_PRICE - 1.0).is_err());
    }

    #[test]
    fn launches_need_the_propellant() {
        let trip = Trip {
            delta_v: 9_000.0,
            propellant: 120.0,
        };
        assert!(launch_check(&ship(120.0), &trip).is_ok());
        let err = launch_check(&ship(100.0), &trip).unwrap_err();
        assert!(err.contains("20"), "says how much is missing: {err}");
    }

    #[test]
    fn worlds_of_a_system_share_a_base_name() {
        assert_eq!(destination_name("Home", Some("Vashar")), "Home - Vashar");
        assert_eq!(
            destination_name("Home - Vashar", Some("Oolo")),
            "Home - Oolo"
        );
        assert_eq!(destination_name("Home - Vashar", None), "Home");
    }

    #[test]
    fn refuelling_stops_at_a_full_tank() {
        let mut s = ship(0.0);
        refuel(&mut s, 1.0);
        assert!(s.hydrogen > 0.0);
        refuel(&mut s, 1e9);
        assert!((s.hydrogen - SHUTTLE.tank).abs() < 1e-9);
    }
}

pub use screen::ShipsPlugin;

/// The ships in the world: models, refuelling, boarding and launch.
mod screen {
    use bevy::prelude::*;
    use universe_core::Seed;
    use universe_procgen::astro::{AU, Body, SHUTTLE, system};
    use universe_procgen::edits::Edits;
    use universe_procgen::voxel::Voxel;
    use universe_render::{InWorld, WorldGen};

    use super::{OwnedShip, Possessions, destination_name, launch_check, refuel};
    use crate::keymap::{Action, Keymap};
    use crate::player::Player;
    use crate::save;
    use crate::session::{Saver, Session};
    use crate::settings_ui::ConsoleOpen;

    /// Boarding range, voxels.
    const REACH: f32 = 6.0;
    /// Water within this many voxels of a parked ship feeds its electrolyser.
    const INTAKE: i32 = 8;

    /// A ship's model in the world.
    #[derive(Component)]
    struct ShipModel;

    /// The ship screen is open: ship index and selected destination.
    #[derive(Resource)]
    pub struct ShipOpen {
        ship: usize,
        selected: usize,
        message: String,
    }

    #[derive(Component)]
    struct Panel;

    #[derive(Debug, Default)]
    pub struct ShipsPlugin;

    impl Plugin for ShipsPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<Possessions>().add_systems(
                Update,
                (
                    park,
                    sync_models,
                    electrolyse,
                    board.run_if(not(resource_exists::<ConsoleOpen>)),
                    (keys, draw).distributive_run_if(resource_exists::<ShipOpen>),
                )
                    .chain()
                    .in_set(InWorld),
            );
        }
    }

    /// Places newly acquired or arrived ships beside the player.
    fn park(
        session: Res<Session>,
        player: Single<&Player>,
        mut owned: ResMut<Possessions>,
        world: Res<WorldGen>,
    ) {
        let here = session.name.as_str();
        if !owned
            .ships
            .iter()
            .any(|s| s.world == here && s.pos.is_none())
        {
            return;
        }
        let [x, _, z] = player.body.pos;
        let (sx, sz) = (x + 3.0, z + 3.0);
        let ground = f64::from(world.world.surface_at(sx.floor() as i32, sz.floor() as i32));
        for ship in owned
            .ships
            .iter_mut()
            .filter(|s| s.world == here && s.pos.is_none())
        {
            ship.pos = Some([sx, ground + 1.0, sz]);
        }
    }

    /// Spawns models for the ships parked in this world.
    fn sync_models(
        mut commands: Commands,
        session: Res<Session>,
        owned: Res<Possessions>,
        models: Query<Entity, With<ShipModel>>,
        mut meshes: ResMut<Assets<Mesh>>,
        mut materials: ResMut<Assets<StandardMaterial>>,
    ) {
        if !owned.is_changed() {
            return;
        }
        for e in &models {
            commands.entity(e).despawn();
        }
        let hull = materials.add(StandardMaterial {
            base_color: Color::srgb(0.78, 0.8, 0.84),
            metallic: 0.8,
            perceptual_roughness: 0.35,
            ..default()
        });
        let dark = materials.add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.13, 0.15),
            metallic: 0.6,
            perceptual_roughness: 0.5,
            ..default()
        });
        let glow = materials.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.8, 1.0),
            emissive: LinearRgba::rgb(2.0, 6.0, 10.0),
            ..default()
        });
        for ship in &owned.ships {
            let (Some(pos), true) = (ship.pos, ship.world == session.name) else {
                continue;
            };
            let at = Vec3::new(pos[0] as f32, pos[1] as f32 - 1.0, pos[2] as f32);
            commands
                .spawn((
                    ShipModel,
                    Transform::from_translation(at),
                    Visibility::default(),
                ))
                .with_children(|p| {
                    // Hydrogen tank and crew cabin stacked on landing legs.
                    let mut part = |mesh: Mesh, material: &Handle<StandardMaterial>, y: f32| {
                        p.spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(material.clone()),
                            Transform::from_xyz(0.0, y, 0.0),
                        ));
                    };
                    part(Cylinder::new(1.6, 6.0).into(), &hull, 4.5);
                    part(Cylinder::new(1.4, 2.2).into(), &dark, 8.6);
                    part(
                        Cone {
                            radius: 1.4,
                            height: 1.8,
                        }
                        .into(),
                        &hull,
                        10.6,
                    );
                    part(Cylinder::new(0.9, 0.9).into(), &dark, 1.05);
                    part(Cylinder::new(0.6, 0.15).into(), &glow, 0.55);
                    for k in 0..4 {
                        let a = k as f32 * std::f32::consts::FRAC_PI_2;
                        p.spawn((
                            Mesh3d(meshes.add(Cuboid::new(0.25, 3.0, 0.25))),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_xyz(2.0 * a.cos(), 1.5, 2.0 * a.sin()).with_rotation(
                                Quat::from_rotation_z(0.25 * a.cos())
                                    * Quat::from_rotation_x(-0.25 * a.sin()),
                            ),
                        ));
                    }
                });
        }
    }

    /// Parked ships split water or ice within reach into hydrogen.
    fn electrolyse(
        time: Res<Time>,
        session: Res<Session>,
        world: Res<WorldGen>,
        mut owned: ResMut<Possessions>,
        mut since: Local<f32>,
    ) {
        *since += time.delta_secs();
        if *since < 1.0 {
            return;
        }
        let dt = f64::from(std::mem::take(&mut *since));
        // Checked once a second: a scan of the intake volume.
        let watery = |v: Voxel| matches!(v, Voxel::ICE | Voxel::SNOW);
        let ships: Vec<(usize, [f64; 3])> = owned
            .ships
            .iter()
            .enumerate()
            .filter(|(_, s)| s.world == session.name)
            .filter_map(|(i, s)| s.pos.map(|p| (i, p)))
            .collect();
        for (i, p) in ships {
            let c = p.map(|k| k.floor() as i32);
            let near = (-INTAKE..=INTAKE).any(|dx| {
                (-INTAKE..=INTAKE).any(|dz| {
                    (-4..=2).any(|dy| watery(world.voxel(c[0] + dx, c[1] + dy, c[2] + dz)))
                })
            });
            if near {
                refuel(&mut owned.ships[i], dt);
            }
        }
    }

    /// `B` near a parked ship opens its screen.
    fn board(
        mut commands: Commands,
        keys: Res<ButtonInput<KeyCode>>,
        map: Res<Keymap>,
        session: Res<Session>,
        player: Single<&Player>,
        owned: Res<Possessions>,
        open: Option<Res<ShipOpen>>,
    ) {
        if open.is_some() || !keys.just_pressed(map.key(Action::Board)) {
            return;
        }
        let me = player.body.pos;
        let near = owned.ships.iter().position(|s| {
            s.world == session.name
                && s.pos.is_some_and(|p| {
                    ((p[0] - me[0]).powi(2) + (p[2] - me[2]).powi(2)).sqrt() < f64::from(REACH)
                })
        });
        if let Some(ship) = near {
            commands.insert_resource(ShipOpen {
                ship,
                selected: 0,
                message: String::new(),
            });
        }
    }

    /// The system's bodies and which one is here.
    fn bodies(session: &Session) -> (Vec<Body>, usize) {
        let bodies = system(Seed(session.home));
        let here = bodies
            .iter()
            .position(|b| b.seed.0 == session.seed)
            .unwrap_or(0);
        (bodies, here)
    }

    #[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
    fn keys(
        mut commands: Commands,
        keys: Res<ButtonInput<KeyCode>>,
        session: Res<Session>,
        mut open: ResMut<ShipOpen>,
        saver: Saver,
        mut exit: MessageWriter<AppExit>,
        panel: Query<Entity, With<Panel>>,
    ) {
        let (bodies, here) = bodies(&session);
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyQ) {
            commands.remove_resource::<ShipOpen>();
            for e in &panel {
                commands.entity(e).despawn();
            }
            return;
        }
        if keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::ArrowDown) {
            open.selected = (open.selected + 1) % bodies.len();
        }
        if keys.just_pressed(KeyCode::KeyK) || keys.just_pressed(KeyCode::ArrowUp) {
            open.selected = (open.selected + bodies.len() - 1) % bodies.len();
        }
        if !keys.just_pressed(KeyCode::Enter) {
            return;
        }
        if open.selected == here {
            open.message = "you are already here".into();
            return;
        }
        let to = &bodies[open.selected];
        let trip = SHUTTLE.trip(&bodies[here], to);
        let ship = open.ship;
        let Some(mut here_state) = saver.state() else {
            return;
        };
        if let Err(e) = launch_check(&here_state.possessions.ships[ship], &trip) {
            open.message = e;
            return;
        }
        let Some((root, _)) = saver.root() else {
            open.message = "this world is not saved, so it cannot be left".into();
            return;
        };
        let dest = destination_name(
            &session.name,
            (open.selected != 0).then_some(to.name.as_str()),
        );
        // Burn, fly, and hand the ship to the destination world; the game
        // restarts there, so only the saved copy needs the change.
        let flown = &mut here_state.possessions.ships[ship];
        flown.hydrogen -= trip.propellant;
        flown.world.clone_from(&dest);
        flown.pos = None;
        let written = arrive(&root, &dest, to, &here_state)
            .and_then(|()| save::save(&root, &here_state, saver.edits()).map(|_| ()));
        match written {
            Ok(()) => {
                // The exit save must not bring the ship back.
                commands.insert_resource(here_state.possessions);
                relaunch(&dest, session.online);
                exit.write(AppExit::Success);
            }
            Err(e) => open.message = format!("launch aborted: {e}"),
        }
    }

    /// Writes the destination world so it opens with the player arriving.
    fn arrive(
        root: &std::path::Path,
        dest: &str,
        body: &Body,
        from: &save::WorldState,
    ) -> Result<(), save::SaveError> {
        let dir = root.join(save::slug(dest));
        let (mut state, edits) = if dir.exists() {
            save::load(&dir)?
        } else {
            (super::fresh_destination(from), Edits::default())
        };
        dest.clone_into(&mut state.name);
        state.seed = body.seed.0;
        state.system = from.system;
        super::carry_over(&mut state, from);
        state.arrival = true;
        state.credits_in = from.society.as_ref().map(|s| s.credits);
        save::save(root, &state, &edits).map(|_| ())
    }

    /// Starts the game again in the destination world.
    fn relaunch(world: &str, online: bool) {
        let Ok(exe) = std::env::current_exe() else {
            error!("cannot find the game binary to relaunch");
            return;
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--world", world]);
        if online {
            cmd.arg("--online");
        }
        if let Err(e) = cmd.spawn() {
            error!("relaunch failed: {e}");
        }
    }

    fn draw(
        mut commands: Commands,
        session: Res<Session>,
        open: Res<ShipOpen>,
        owned: Res<Possessions>,
        mut panel: Query<&mut Text, With<Panel>>,
    ) {
        use std::fmt::Write as _;
        let (bodies, here) = bodies(&session);
        let ship: &OwnedShip = &owned.ships[open.ship];
        let mut out = format!(
            "{}  -  {}\nhydrogen {:.0} / {:.0} kg   (parked by water or ice, the reactor refills it)\n\n",
            ship.name, SHUTTLE.name, ship.hydrogen, SHUTTLE.tank
        );
        out.push_str("   planet         world          g m/s2  orbit AU   dv km/s   H2 kg\n");
        for (i, b) in bodies.iter().enumerate() {
            let cursor = if i == open.selected { ">" } else { " " };
            let trip = SHUTTLE.trip(&bodies[here], b);
            let (dv, h2) = if i == here {
                ("  here".to_owned(), String::new())
            } else {
                (
                    format!("{:7.2}", trip.delta_v / 1000.0),
                    format!("{:7.0}", trip.propellant),
                )
            };
            let _ = writeln!(
                out,
                "{cursor}  {:<14} {:<14} {:6.2}  {:7.2}   {dv}   {h2}",
                b.name,
                format!("{:?}", b.kind),
                b.gravity(),
                b.orbit / AU,
            );
        }
        out.push_str("\nj/k choose   enter launch   esc leave\n");
        if !open.message.is_empty() {
            let _ = write!(out, "\n{}", open.message);
        }
        if let Ok(mut text) = panel.single_mut() {
            if text.0 != out {
                text.0 = out;
            }
            return;
        }
        commands.spawn((
            Panel,
            Text::new(out),
            TextFont {
                font_size: bevy::text::FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.95, 1.0)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.9)),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(18.0),
                left: Val::Percent(14.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..default()
            },
        ));
    }
}
