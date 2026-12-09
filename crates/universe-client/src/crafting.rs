//! Inventory and crafting screen (`Tab`).
//!
//! Lists the suit's cargo (kg of each resource against its capacity), the
//! items carried, and every recipe with whether it can be made here: a
//! recipe needs its station within [`STATION_REACH`] voxels. `j`/`k` move,
//! `Enter` crafts, `h`/`l` pick a carried resource and `x` dumps it (a full
//! suit must never leave you stuck), `n` switches to the knowledge map,
//! `Tab`/`Esc` close. Only recipes the survivor knows are listed.

use universe_procgen::craft::{Recipe, Station};
use universe_procgen::knowledge::{Graph, Mind};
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

/// Indices into `all` of the recipes `mind` knows how to make, in order.
#[must_use]
pub fn visible(all: &[Recipe], mind: &Mind) -> Vec<usize> {
    let graph = Graph::embedded();
    (0..all.len())
        .filter(|&i| mind.can_craft(graph, &all[i].output.id()))
        .collect()
}

/// A cursor kept inside a list of `len` rows (0 when empty).
#[must_use]
pub fn clamp(cursor: usize, len: usize) -> usize {
    cursor.min(len.saturating_sub(1))
}

/// The row of recipe `index` in `shown`, or the old row clamped if it is gone.
#[must_use]
pub fn reanchor(shown: &[usize], index: usize, row: usize) -> usize {
    shown
        .iter()
        .position(|&i| i == index)
        .unwrap_or_else(|| clamp(row, shown.len()))
}

pub use screen::{CraftingOpen, CraftingPlugin};

/// The screen in the ECS.
mod screen {
    use std::fmt::Write as _;

    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::prelude::*;
    use bevy::window::{CursorGrabMode, CursorOptions};
    use universe_procgen::craft::{Item, Recipe, recipes};
    use universe_procgen::knowledge::{ActionKind, Graph, RowState, rows};
    use universe_procgen::matter::Resource as Element;
    use universe_render::{InWorld, WorldGen};

    use super::{clamp, reanchor, stations_near, visible};
    use crate::dialogue::News;
    use crate::inventory::Inventory;
    use crate::knowledge::{Equipment, Memory, learn};
    use crate::player::Player;
    use crate::settings_ui::ConsoleOpen;

    /// Present while the screen is open; holds the cursor row.
    #[derive(Resource, Debug, Default)]
    pub struct CraftingOpen {
        /// Row among the visible recipes.
        cursor: usize,
        pane: Pane,
        /// Row of the knowledge map.
        node: usize,
        /// Selected carried resource (index among those with mass).
        dump: usize,
        message: String,
    }

    /// What the screen shows below the cargo.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    enum Pane {
        #[default]
        Crafting,
        Knowledge,
        Memories,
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
        (mut memory, mut news, mut equipment): (ResMut<Memory>, ResMut<News>, ResMut<Equipment>),
    ) {
        let Some(mut open) = open else {
            events.clear();
            return;
        };
        let all = recipes();
        let graph = Graph::embedded();
        for ev in events.read() {
            if ev.state != ButtonState::Pressed {
                continue;
            }
            let shown = visible(&all, &memory.0);
            let nodes = rows(graph, &memory.0);
            let len = match open.pane {
                Pane::Crafting | Pane::Memories => shown.len(),
                Pane::Knowledge => nodes.len(),
            };
            let row = match open.pane {
                Pane::Crafting | Pane::Memories => &mut open.cursor,
                Pane::Knowledge => &mut open.node,
            };
            match &ev.logical_key {
                Key::Character(c) if c.as_str() == "j" => *row = clamp(*row + 1, len),
                Key::ArrowDown => *row = clamp(*row + 1, len),
                Key::Character(c) if c.as_str() == "k" => *row = row.saturating_sub(1),
                Key::ArrowUp => *row = row.saturating_sub(1),
                Key::Character(c) if c.as_str() == "n" => {
                    open.pane = match open.pane {
                        Pane::Crafting => Pane::Knowledge,
                        Pane::Knowledge if equipment.modules().memories => Pane::Memories,
                        Pane::Knowledge | Pane::Memories => Pane::Crafting,
                    };
                }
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
                Key::Enter if open.pane == Pane::Knowledge => {
                    if !equipment.modules().progress {
                        open.message = "a wrist computer would keep notes on this".into();
                    } else if let Some(n) = nodes
                        .get(clamp(open.node, len))
                        .and_then(|r| graph.get(&r.id))
                    {
                        open.message = format!("{}: {}", n.title, n.summary);
                    }
                }
                Key::Enter if open.pane == Pane::Memories => {}
                Key::Enter => {
                    let Some(&i) = shown.get(clamp(open.cursor, len)) else {
                        continue;
                    };
                    let recipe = &all[i];
                    let here = stations_here(&world, &player);
                    open.message = match inventory.cargo.craft(recipe, &here) {
                        Ok(()) => {
                            if let Item::Gear(g) = recipe.output
                                && equipment.equip(g)
                                && inventory.cargo.take(recipe.output)
                            {
                                news.post(&[format!("Equipped the {}.", g.name())]);
                            }
                            inventory.refresh_hotbar();
                            learn(
                                &mut memory,
                                &mut news,
                                world.world.seed,
                                ActionKind::Craft,
                                &recipe.output.id(),
                            );
                            // Newly known recipes may be listed above this one.
                            open.cursor = reanchor(&visible(&all, &memory.0), i, open.cursor);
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
        (jobs, owned, memory, equipment): (
            Res<crate::dialogue::Jobs>,
            Res<crate::ships::Possessions>,
            Res<Memory>,
            Res<Equipment>,
        ),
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
        if open.pane == Pane::Memories {
            memories(&mut out, &memory, world.world.seed);
            let _ = write!(out, "\n{}\nn crafting   tab close", open.message);
            text.0 = out;
            return;
        }
        if open.pane == Pane::Knowledge {
            knowledge(&mut out, &memory, open.node, equipment.modules().progress);
            let _ = write!(
                out,
                "\n{}\nj/k move   enter read   n memories   tab close",
                open.message
            );
            text.0 = out;
            return;
        }
        recipe_list(&mut out, &memory, cargo, &here, open.cursor);
        let _ = write!(
            out,
            "\n{}\nj/k move   enter craft   h/l pick cargo   x dump it   n knowledge   tab close",
            open.message
        );
        text.0 = out;
    }

    /// The recipes the survivor knows, marking those makeable here.
    fn recipe_list(
        out: &mut String,
        memory: &Memory,
        cargo: &universe_procgen::craft::Cargo,
        here: &[universe_procgen::craft::Station],
        cursor: usize,
    ) {
        out.push_str("\nRECIPES                         station      needs (kg)\n");
        let all = recipes();
        let shown = visible(&all, &memory.0);
        let cursor = clamp(cursor, shown.len());
        for (row, &i) in shown.iter().enumerate() {
            let r = &all[i];
            let mark = if row == cursor { ">" } else { " " };
            let state = match cargo.check(r, here) {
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
    }

    /// What the survivor remembers of the accident, earliest first.
    fn memories(out: &mut String, memory: &Memory, seed: universe_core::Seed) {
        out.push_str("\nMEMORIES\n");
        let recalled = universe_procgen::memory::Memories::embedded().recalled(
            Graph::embedded(),
            &memory.0,
            seed,
        );
        for line in &recalled {
            let _ = writeln!(out, "  - {line}");
        }
    }

    /// The knowledge map as text, grouped by domain.
    fn knowledge(out: &mut String, memory: &Memory, cursor: usize, progress: bool) {
        let all = rows(Graph::embedded(), &memory.0);
        let cursor = clamp(cursor, all.len());
        out.push_str("\nKNOWLEDGE\n");
        let mut domain = "";
        for (i, r) in all.iter().enumerate() {
            if r.domain != domain {
                domain = &r.domain;
                let _ = writeln!(out, "  {}", domain.to_uppercase());
            }
            let mark = if i == cursor { ">" } else { " " };
            let _ = match r.state {
                RowState::Known => writeln!(out, "{mark}   ■ {}", r.title),
                RowState::Noted { xp, of } if progress => {
                    writeln!(out, "{mark}   ▪ {}  {xp}/{of}", r.title)
                }
                RowState::Noted { .. } => writeln!(out, "{mark}   ▪ {}", r.title),
                RowState::Frontier => writeln!(out, "{mark}   □ {}", r.title),
            };
        }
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
    use universe_core::Seed;
    use universe_procgen::craft::recipes;
    use universe_procgen::knowledge::{Graph, Mind};

    #[test]
    fn starts_see_only_known_recipes() {
        let all = recipes();
        let index = |id: &str| all.iter().position(|r| r.output.id() == id).unwrap();
        let start = visible(&all, &Mind::starting(Graph::embedded(), Seed(1)));
        assert!(start.contains(&index("flask")));
        assert!(!start.contains(&index("tool:pickaxe")));
        assert_eq!(visible(&all, &Mind::legacy()).len(), all.len());
    }

    #[test]
    fn learning_keeps_the_cursor_on_its_recipe() {
        let all = recipes();
        let index = |id: &str| all.iter().position(|r| r.output.id() == id).unwrap();
        let mut mind = Mind::starting(Graph::embedded(), Seed(1));
        for id in [
            "woodworking",
            "ore_recognition",
            "ceramics",
            "iron_smelting",
            "electricity",
        ] {
            mind.known.insert(id.into());
        }
        let pickaxe = index("tool:pickaxe");
        let before = visible(&all, &mind);
        let cursor = before.iter().position(|&i| i == pickaxe).unwrap();
        mind.known.insert("machining".into()); // unlocks the fabricator, listed above
        let after = visible(&all, &mind);
        assert_eq!(after[reanchor(&after, pickaxe, cursor)], pickaxe);
        assert_eq!(reanchor(&[], pickaxe, 4), 0);
    }

    #[test]
    fn cursor_is_clamped_to_visible() {
        assert_eq!(clamp(5, 3), 2);
        assert_eq!(clamp(4, 0), 0);
        assert_eq!(clamp(1, 3), 1);
    }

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
