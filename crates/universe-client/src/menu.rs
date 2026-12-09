//! Start menu: pick a saved world or start a new one, online or offline.
//!
//! Keys are vim-like, as in the settings console: `j`/`k` (or arrows) move,
//! `Enter` plays, `o` toggles the p2p network, `q` quits.

use std::path::{Path, PathBuf};

use crate::save::{WorldState, slug};

/// A row of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    New,
    World {
        dir: PathBuf,
        name: String,
        seed: u64,
        saved_at: u64,
    },
}

/// What the player chose.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    Play {
        name: String,
        seed: u64,
        dir: PathBuf,
        online: bool,
    },
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Top,
    Bottom,
    Enter,
    Online,
    Quit,
}

/// The menu's state, free of any rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub online: bool,
    /// Where new worlds are created.
    root: PathBuf,
    /// Seed for a new world.
    fresh_seed: u64,
}

impl Menu {
    #[must_use]
    pub fn new(
        root: &Path,
        worlds: Vec<(PathBuf, WorldState)>,
        fresh_seed: u64,
        online: bool,
    ) -> Self {
        let mut rows = vec![Row::New];
        rows.extend(worlds.into_iter().map(|(dir, s)| Row::World {
            dir,
            name: s.name,
            seed: s.seed,
            saved_at: s.saved_at,
        }));
        Self {
            rows,
            cursor: 0,
            online,
            root: root.to_owned(),
            fresh_seed,
        }
    }

    pub fn key(&mut self, key: MenuKey) -> Option<Choice> {
        let last = self.rows.len().saturating_sub(1);
        match key {
            MenuKey::Up => self.cursor = self.cursor.saturating_sub(1),
            MenuKey::Down => self.cursor = (self.cursor + 1).min(last),
            MenuKey::Top => self.cursor = 0,
            MenuKey::Bottom => self.cursor = last,
            MenuKey::Online => self.online = !self.online,
            MenuKey::Quit => return Some(Choice::Quit),
            MenuKey::Enter => return Some(self.choose()),
        }
        None
    }

    fn choose(&self) -> Choice {
        let online = self.online;
        match &self.rows[self.cursor] {
            Row::World {
                dir, name, seed, ..
            } => Choice::Play {
                name: name.clone(),
                seed: *seed,
                dir: dir.clone(),
                online,
            },
            Row::New => {
                let name = self.unused_name();
                Choice::Play {
                    dir: self.root.join(slug(&name)),
                    name,
                    seed: self.fresh_seed,
                    online,
                }
            }
        }
    }

    /// `World N`, counting up from the number of saves until the name is free.
    fn unused_name(&self) -> String {
        let taken = |candidate: &str| {
            self.rows.iter().any(|r| match r {
                Row::World { name, dir, .. } => {
                    name == candidate || dir.file_name().is_some_and(|f| *f == *slug(candidate))
                }
                Row::New => false,
            })
        };
        // One more candidate than there are rows always yields a free name.
        (self.rows.len()..=self.rows.len() * 2 + 1)
            .map(|n| format!("World {n}"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| "World".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::PlayerState;

    fn state(name: &str, seed: u64, saved_at: u64) -> WorldState {
        WorldState {
            name: name.into(),
            seed,
            saved_at,
            player: PlayerState {
                pos: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
                health: 100.0,
                energy: 100.0,
                food: 100.0,
                water: 100.0,
            },
            inventory: crate::inventory::SavedInventory::default(),
            lexicon: Vec::new(),
            society: None,
            possessions: crate::ships::Possessions::default(),
            system: None,
            arrival: false,
            credits_in: None,
            knowledge: None,
            helmet: crate::knowledge::Helmet::Intact,
            generation: 1,
            wrist: false,
            wreck: None,
            scenario: None,
        }
    }

    fn menu() -> Menu {
        let root = PathBuf::from("/w");
        Menu::new(
            &root,
            vec![
                (root.join("world-1"), state("World 1", 11, 200)),
                (root.join("neo"), state("Neo", 22, 100)),
            ],
            99,
            false,
        )
    }

    #[test]
    fn new_world_comes_first_then_saves() {
        let m = menu();
        assert_eq!(m.rows.len(), 3);
        assert_eq!(m.rows[0], Row::New);
        assert!(matches!(&m.rows[1], Row::World { name, .. } if name == "World 1"));
    }

    #[test]
    fn cursor_moves_and_clamps() {
        let mut m = menu();
        m.key(MenuKey::Up);
        assert_eq!(m.cursor, 0);
        m.key(MenuKey::Down);
        m.key(MenuKey::Down);
        m.key(MenuKey::Down);
        assert_eq!(m.cursor, 2);
        m.key(MenuKey::Top);
        assert_eq!(m.cursor, 0);
        m.key(MenuKey::Bottom);
        assert_eq!(m.cursor, 2);
    }

    #[test]
    fn playing_a_save_uses_its_seed_and_directory() {
        let mut m = menu();
        m.key(MenuKey::Down);
        m.key(MenuKey::Down);
        m.key(MenuKey::Online);
        assert_eq!(
            m.key(MenuKey::Enter),
            Some(Choice::Play {
                name: "Neo".into(),
                seed: 22,
                dir: PathBuf::from("/w/neo"),
                online: true,
            })
        );
    }

    #[test]
    fn new_worlds_get_a_fresh_seed_and_an_unused_name() {
        let mut m = menu();
        // "World 1" exists, so the new world is "World 3" (one past the count).
        let Some(Choice::Play {
            name,
            seed,
            dir,
            online,
        }) = m.key(MenuKey::Enter)
        else {
            panic!("no choice");
        };
        assert_eq!((name.as_str(), seed, online), ("World 3", 99, false));
        assert_eq!(dir, PathBuf::from("/w").join(slug("World 3")));
    }

    #[test]
    fn quitting() {
        assert_eq!(menu().key(MenuKey::Quit), Some(Choice::Quit));
    }
}

/// The start screen in the ECS.
pub mod screen {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::prelude::*;

    use super::{Choice, Menu, MenuKey, Row};
    use crate::session;

    /// Present while the start menu is up.
    #[derive(Resource)]
    pub struct MenuState(pub Menu);

    #[derive(Component)]
    struct MenuRoot;

    #[derive(Component)]
    struct MenuList;

    #[derive(Component)]
    struct MenuFooter;

    #[derive(Debug, Default)]
    pub struct MenuPlugin;

    impl Plugin for MenuPlugin {
        fn build(&self, app: &mut App) {
            app.add_systems(Startup, spawn.run_if(resource_exists::<MenuState>))
                .add_systems(
                    Update,
                    (keys, draw)
                        .chain()
                        .distributive_run_if(resource_exists::<MenuState>),
                );
        }
    }

    const ACCENT: Color = Color::srgb(0.35, 0.95, 0.9);
    const DIM: Color = Color::srgb(0.55, 0.6, 0.7);

    fn spawn(mut commands: Commands) {
        let font = |size: f32| TextFont {
            font_size: FontSize::Px(size),
            ..default()
        };
        commands
            .spawn((
                MenuRoot,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(18.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.02, 0.025, 0.05)),
                GlobalZIndex(100),
            ))
            .with_children(|root| {
                root.spawn((Text::new("U N I V E R S E"), font(48.0), TextColor(ACCENT)));
                root.spawn((
                    Text::new(format!(
                        "v{}  -  seeded worlds, p2p, offline-first",
                        env!("CARGO_PKG_VERSION")
                    )),
                    font(14.0),
                    TextColor(DIM),
                ));
                root.spawn((
                    MenuList,
                    Text::default(),
                    font(20.0),
                    TextColor(Color::WHITE),
                    Node {
                        padding: UiRect::all(Val::Px(20.0)),
                        min_width: Val::Px(560.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.1, 0.12, 0.2, 0.6)),
                    BorderColor::all(ACCENT),
                ));
                root.spawn((MenuFooter, Text::default(), font(15.0), TextColor(DIM)));
            });
    }

    fn decode(ev: &KeyboardInput) -> Option<MenuKey> {
        Some(match &ev.logical_key {
            Key::ArrowUp => MenuKey::Up,
            Key::ArrowDown => MenuKey::Down,
            Key::Enter => MenuKey::Enter,
            Key::Escape => MenuKey::Quit,
            Key::Character(c) => match c.as_str() {
                "k" => MenuKey::Up,
                "j" => MenuKey::Down,
                "g" => MenuKey::Top,
                "G" => MenuKey::Bottom,
                "o" => MenuKey::Online,
                "q" => MenuKey::Quit,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn keys(
        mut commands: Commands,
        mut events: MessageReader<KeyboardInput>,
        mut state: ResMut<MenuState>,
        root: Query<Entity, With<MenuRoot>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        for ev in events.read() {
            if ev.state != ButtonState::Pressed {
                continue;
            }
            let Some(key) = decode(ev) else { continue };
            match state.0.key(key) {
                None => {}
                Some(Choice::Quit) => {
                    exit.write(AppExit::Success);
                }
                Some(Choice::Play {
                    name,
                    seed,
                    dir,
                    online,
                }) => {
                    session::begin(&mut commands, &name, seed, Some(dir), online);
                    for e in &root {
                        commands.entity(e).despawn();
                    }
                    commands.remove_resource::<MenuState>();
                    return;
                }
            }
        }
    }

    fn draw(
        state: Res<MenuState>,
        mut list: Single<&mut Text, (With<MenuList>, Without<MenuFooter>)>,
        mut footer: Single<&mut Text, (With<MenuFooter>, Without<MenuList>)>,
    ) {
        if !state.is_changed() {
            return;
        }
        let m = &state.0;
        let mut out = String::new();
        for (i, row) in m.rows.iter().enumerate() {
            let mark = if i == m.cursor { "> " } else { "  " };
            let line = match row {
                Row::New => "+ new world".to_owned(),
                Row::World {
                    name,
                    seed,
                    saved_at,
                    ..
                } => {
                    format!("{name:<18} {:08x}  {}", seed >> 32, ago(*saved_at))
                }
            };
            out.push_str(mark);
            out.push_str(&line);
            out.push('\n');
        }
        if m.rows.len() == 1 {
            out.push_str("\n  (no saved worlds yet)");
        }
        list.0 = out;
        let net = if m.online {
            "ONLINE  p2p (LAN + peers)"
        } else {
            "OFFLINE  solo"
        };
        footer.0 = format!("network: {net}\n\nj/k move   enter play   o online/offline   q quit");
    }

    /// "5m ago", "3h ago", "2d ago" from a Unix time.
    fn ago(saved_at: u64) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let s = now.saturating_sub(saved_at);
        match s {
            0..60 => "just now".into(),
            60..3_600 => format!("{}m ago", s / 60),
            3_600..86_400 => format!("{}h ago", s / 3_600),
            _ => format!("{}d ago", s / 86_400),
        }
    }
}
