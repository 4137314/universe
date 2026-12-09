//! Inventory and crafting screen (`Tab`).
//!
//! Lists the suit's cargo (kg of each resource against its capacity), the
//! items carried, and every recipe with whether it can be made here: a
//! recipe needs its station within [`STATION_REACH`] voxels. `j`/`k` move,
//! `Enter` crafts, `h`/`l` pick a carried resource and `x` dumps it (a full
//! suit must never leave you stuck), `Tab`/`Esc` close.

use universe_procgen::craft::Station;
use universe_procgen::voxel::Voxel;

/// How close a station must be to use it, in voxels.
pub const STATION_REACH: i32 = 4;

/// Stations usable from `centre`: always [`Station::Hand`], plus every
/// station block within [`STATION_REACH`].
#[must_use]
pub fn stations_near(centre: [i32; 3], voxel: impl Fn(i32, i32, i32) -> Voxel) -> Vec<Station> {
    let r = STATION_REACH;
    let mut found = vec![Station::Hand];
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let v = voxel(centre[0] + dx, centre[1] + dy, centre[2] + dz);
                let station = [Station::Workbench, Station::Furnace, Station::Fabricator]
                    .into_iter()
                    .find(|s| s.block() == Some(v));
                if let Some(s) = station
                    && !found.contains(&s)
                {
                    found.push(s);
                }
            }
        }
    }
    found.sort_unstable();
    found
}

pub use screen::{CraftingOpen, CraftingPlugin};

/// The screen in the ECS.
mod screen {
    use std::fmt::Write as _;

    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::prelude::*;
    use bevy::window::{CursorGrabMode, CursorOptions};
    use universe_procgen::craft::{Recipe, recipes};
    use universe_procgen::matter::Resource as Element;
    use universe_render::{InWorld, WorldGen};

    use super::stations_near;
    use crate::inventory::Inventory;
    use crate::player::Player;
    use crate::settings_ui::ConsoleOpen;

    /// Present while the screen is open; holds the cursor row.
    #[derive(Resource, Debug, Default)]
    pub struct CraftingOpen {
        cursor: usize,
        /// Selected carried resource (index among those with mass).
        dump: usize,
        message: String,
    }

    /// The resources carried, in display order.
    fn carried(cargo: &universe_procgen::craft::Cargo) -> Vec<Element> {
        Element::ALL
            .iter()
            .copied()
            .filter(|&r| cargo.kg(r) > 0.0)
            .collect()
    }

    #[derive(Component)]
    struct Panel;

    #[derive(Debug, Default)]
    pub struct CraftingPlugin;

    impl Plugin for CraftingPlugin {
        fn build(&self, app: &mut App) {
            app.add_systems(
                Update,
                (
                    toggle.run_if(not(resource_exists::<ConsoleOpen>)),
                    keys,
                    draw,
                )
                    .chain()
                    .in_set(InWorld),
            );
        }
    }

    fn toggle(
        mut commands: Commands,
        keys: Res<ButtonInput<KeyCode>>,
        open: Option<Res<CraftingOpen>>,
        panel: Query<Entity, With<Panel>>,
        mut cursor: Single<&mut CursorOptions>,
    ) {
        let close = keys.just_pressed(KeyCode::Escape) && open.is_some();
        if !keys.just_pressed(KeyCode::Tab) && !close {
            return;
        }
        if open.is_some() {
            commands.remove_resource::<CraftingOpen>();
            for e in &panel {
                commands.entity(e).despawn();
            }
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        } else {
            commands.insert_resource(CraftingOpen::default());
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
            commands.spawn((
                Panel,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.85, 0.95, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(5.0),
                    top: Val::Percent(6.0),
                    max_width: Val::Percent(90.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.92)),
                GlobalZIndex(50),
            ));
        }
    }

    fn keys(
        mut events: MessageReader<KeyboardInput>,
        open: Option<ResMut<CraftingOpen>>,
        world: Res<WorldGen>,
        player: Single<&Player>,
        mut inventory: ResMut<Inventory>,
    ) {
        let Some(mut open) = open else {
            events.clear();
            return;
        };
        let all = recipes();
        for ev in events.read() {
            if ev.state != ButtonState::Pressed {
                continue;
            }
            match &ev.logical_key {
                Key::Character(c) if c.as_str() == "j" => {
                    open.cursor = (open.cursor + 1).min(all.len() - 1);
                }
                Key::ArrowDown => open.cursor = (open.cursor + 1).min(all.len() - 1),
                Key::Character(c) if c.as_str() == "k" => {
                    open.cursor = open.cursor.saturating_sub(1);
                }
                Key::ArrowUp => open.cursor = open.cursor.saturating_sub(1),
                Key::Character(c) if c.as_str() == "l" => open.dump += 1,
                Key::ArrowRight => open.dump += 1,
                Key::Character(c) if c.as_str() == "h" => {
                    open.dump = open.dump.saturating_sub(1);
                }
                Key::ArrowLeft => open.dump = open.dump.saturating_sub(1),
                Key::Character(c) if c.as_str() == "x" => {
                    let held = carried(&inventory.cargo);
                    if let Some(&r) = held.get(open.dump.min(held.len().saturating_sub(1))) {
                        let kg = inventory.cargo.dump(r);
                        open.message = format!("dumped {kg:.2} kg of {}", r.name());
                    }
                }
                Key::Enter => {
                    let recipe = &all[open.cursor];
                    let here = stations_here(&world, &player);
                    open.message = match inventory.cargo.craft(recipe, &here) {
                        Ok(()) => {
                            inventory.refresh_hotbar();
                            format!("made {}", recipe.output.name())
                        }
                        Err(e) => format!("{}: {e}", recipe.output.name()),
                    };
                }
                _ => {}
            }
        }
    }

    fn stations_here(world: &WorldGen, player: &Player) -> Vec<universe_procgen::craft::Station> {
        let p = player.body.pos.map(|c| c.floor() as i32);
        stations_near(p, |x, y, z| world.voxel(x, y, z))
    }

    fn draw(
        open: Option<Res<CraftingOpen>>,
        inventory: Res<Inventory>,
        world: Res<WorldGen>,
        player: Single<&Player>,
        politics: Option<Res<crate::dialogue::Politics>>,
        (jobs, owned): (Res<crate::dialogue::Jobs>, Res<crate::ships::Possessions>),
        mut panel: Query<&mut Text, With<Panel>>,
    ) {
        let (Some(open), Ok(mut text)) = (open, panel.single_mut()) else {
            return;
        };
        let here = stations_here(&world, &player);
        let cargo = &inventory.cargo;
        let mut out = format!(
            "CARGO  {:.1} / {:.0} kg        stations here: {}\n",
            cargo.mass(),
            cargo.capacity,
            here.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ")
        );
        let held = carried(cargo);
        let pick = open.dump.min(held.len().saturating_sub(1));
        let res: Vec<String> = held
            .iter()
            .enumerate()
            .map(|(i, &r)| {
                let line = format!("{} {:.2}", r.symbol(), cargo.kg(r));
                if i == pick { format!("[{line}]") } else { line }
            })
            .collect();
        let _ = writeln!(
            out,
            "  {}",
            if res.is_empty() {
                "(empty: dig something)".into()
            } else {
                res.join("   ")
            }
        );
        let items: Vec<String> = cargo
            .items
            .iter()
            .map(|(i, n)| format!("{} x{n}", i.name()))
            .collect();
        if !items.is_empty() {
            let _ = writeln!(out, "  items: {}", items.join(", "));
        }
        if let Some(p) = &politics {
            let s = &p.0;
            let _ = writeln!(out, "\n{:.2} cr   title: {}", s.credits, s.title());
            for (i, f) in s.factions.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "  {:<12} {:<9} {:+4.0}{}",
                    f.name,
                    s.rank(i).name(),
                    s.standing[i],
                    if s.bounty[i] > 0.0 {
                        format!("   bounty {:.0} cr", s.bounty[i])
                    } else {
                        String::new()
                    }
                );
            }
            for j in &jobs.0 {
                let _ = writeln!(
                    out,
                    "  job for the {}: {:.0} cr",
                    s.factions[j.faction()].name,
                    j.reward()
                );
            }
            for e in s.chronicle.iter().rev().take(3) {
                let _ = writeln!(out, "  * {}", e.text);
            }
        }
        if !owned.ships.is_empty() {
            out.push_str("\nPOSSESSIONS\n");
            for ship in &owned.ships {
                let _ = writeln!(
                    out,
                    "  {}   shuttle on {}   H2 {:.0} kg",
                    ship.name, ship.world, ship.hydrogen
                );
            }
        }
        out.push_str("\nRECIPES                         station      needs (kg)\n");
        for (i, r) in recipes().iter().enumerate() {
            let mark = if i == open.cursor { ">" } else { " " };
            let state = match cargo.check(r, &here) {
                Ok(()) => "READY ".to_owned(),
                Err(_) => "      ".to_owned(),
            };
            let _ = writeln!(
                out,
                "{mark} {state}{:<24} {:<12} {}",
                r.output.name(),
                r.station.name(),
                bill(r)
            );
        }
        let _ = write!(
            out,
            "\n{}\nj/k move   enter craft   h/l pick cargo   x dump it   tab close",
            open.message
        );
        text.0 = out;
    }

    fn bill(r: &Recipe) -> String {
        r.inputs
            .iter()
            .map(|(res, kg)| format!("{} {kg:.2}", res.symbol()))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_stations_are_found() {
        let world = |x: i32, y: i32, z: i32| match (x, y, z) {
            (3, 0, 0) => Voxel::FURNACE,
            (0, 1, -2) => Voxel::WORKBENCH,
            (9, 0, 0) => Voxel::FABRICATOR,
            _ => Voxel::AIR,
        };
        let s = stations_near([0, 0, 0], world);
        assert_eq!(s, vec![Station::Hand, Station::Workbench, Station::Furnace]);
        assert_eq!(stations_near([100, 0, 0], world), vec![Station::Hand]);
    }
}
