//! Heads-up display: crosshair, vitals, compass, hotbar and damage flash.
//!
//! Everything is plain Bevy UI at native resolution over the pixel canvas;
//! hotbar icons are tiles of the voxel atlas, so they match the world.

use std::fmt::Write as _;

use bevy::prelude::*;
use universe_procgen::biome::Biome;
use universe_render::{AtlasImage, WorldGen};
use universe_render::{InWorld, WorldReady};

use universe_procgen::craft::Item;
use universe_procgen::matter::Tool;

use crate::interact::Digging;
use crate::inventory::{Inventory, SLOTS};
use crate::knowledge::Equipment;
use crate::player::Player;
use crate::session::SaveNotice;
use crate::vitals::{MAX, Vitals, compass};
use universe_procgen::moves::STAMINA_MAX;

const CYAN: Color = Color::srgb(0.3, 1.0, 1.0);
const MAGENTA: Color = Color::srgb(1.0, 0.25, 0.8);
const HEALTH: Color = Color::srgb(1.0, 0.22, 0.35);
const PANEL: Color = Color::srgba(0.02, 0.03, 0.07, 0.7);
const SLOT: f32 = 44.0;

#[derive(Debug, Default)]
pub struct HudPlugin;

#[derive(Component)]
struct HealthFill;

#[derive(Component)]
struct EnergyFill;

/// The stamina bar's fill, under the vitals.
#[derive(Component)]
struct StaminaFill;

/// Stamina: pale yellow-green, apart from energy's cyan.
const STAMINA: Color = Color::srgb(0.75, 0.95, 0.4);

/// Food and water reserves.
#[derive(Component)]
struct NeedFill(bool);

#[derive(Component)]
struct CompassText;

#[derive(Component)]
struct SlotFrame(usize);

#[derive(Component)]
struct SlotIcon(usize);

#[derive(Component)]
struct SlotCount(usize);

#[derive(Component)]
struct DamageFlash {
    last_health: f32,
    alpha: f32,
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(WorldReady, spawn).add_systems(
            Update,
            (
                vitals,
                stamina_bar,
                needs,
                heading,
                hotbar,
                damage_flash,
                dig_line,
                status_line,
                helmet,
                scanner,
            )
                .in_set(InWorld),
        );
    }
}

fn font(size: f32) -> TextFont {
    TextFont {
        font_size: FontSize::Px(size),
        ..default()
    }
}

fn spawn(mut commands: Commands, atlas: Res<AtlasImage>) {
    spawn_crosshair(&mut commands);
    spawn_vitals(&mut commands);
    spawn_compass(&mut commands);
    spawn_hotbar(&mut commands, &atlas);
    spawn_flash(&mut commands);
    commands.spawn((
        StatusLine,
        Text::default(),
        font(14.0),
        TextColor(Color::srgb(1.0, 0.85, 0.4)),
        TextLayout::justify(Justify::Right),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(26.0),
            right: Val::Px(10.0),
            // Long thoughts wrap instead of running over the vitals, top left.
            max_width: Val::Percent(55.0),
            ..default()
        },
    ));
    commands.spawn((
        ScannerLine,
        Text::default(),
        font(13.0),
        TextColor(Color::srgb(0.55, 1.0, 0.75)),
        TextLayout::justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(58.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    commands.spawn((
        DigLine,
        Text::default(),
        font(14.0),
        TextColor(Color::srgb(0.8, 0.95, 1.0)),
        TextLayout::justify(Justify::Center),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(54.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
}

/// Credits, title and the latest news, top right.
#[derive(Component)]
struct StatusLine;

fn status_line(
    politics: Option<Res<crate::dialogue::Politics>>,
    news: Res<crate::dialogue::News>,
    (equipment, session): (Res<Equipment>, Res<crate::session::Session>),
    mut line: Single<&mut Text, With<StatusLine>>,
) {
    let mut out = String::new();
    // A cracked helmet still speaks the survivor's thoughts, but shows no status.
    // Nobody to trade with when alone: no credits or standing to show.
    let shown = equipment.modules().status && session.people();
    if let (Some(p), true) = (politics, shown) {
        out = format!("{:.2} cr   |   {}", p.0.credits, p.0.title());
        let bounty: f32 = p.0.bounty.iter().sum();
        if bounty > 0.0 {
            let _ = write!(out, "   |   WANTED {bounty:.0} cr");
        }
        out.push('\n');
    }
    if news.left > 0.0 {
        out.push_str(&news.text);
    }
    if line.0 != out {
        line.0 = out;
    }
}

/// Dig progress and the latest dig or save message, under the crosshair.
#[derive(Component)]
struct DigLine;

fn dig_line(
    digging: Res<Digging>,
    notice: Res<SaveNotice>,
    mut line: Single<&mut Text, With<DigLine>>,
) {
    let mut out = String::new();
    if digging.cell.is_some() && digging.progress > 0.0 {
        let filled = (digging.progress.clamp(0.0, 1.0) * 20.0) as usize;
        out = format!("[{}{}]", "#".repeat(filled), ".".repeat(20 - filled));
    }
    if digging.status_left > 0.0 {
        out.push('\n');
        out.push_str(&digging.status);
    }
    if notice.left > 0.0 {
        out.push('\n');
        out.push_str(&notice.text);
    }
    if line.0 != out {
        line.0 = out;
    }
}

fn spawn_crosshair(commands: &mut Commands) {
    // Crosshair: four ticks around a gap, so the target stays visible.
    for (w, h, dx, dy) in [
        (8., 2., -11., -1.),
        (8., 2., 3., -1.),
        (2., 8., -1., -11.),
        (2., 8., -1., 3.),
    ] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                width: px(w),
                height: px(h),
                margin: UiRect::new(px(dx), Val::Auto, px(dy), Val::Auto),
                ..default()
            },
            BackgroundColor(CYAN.with_alpha(0.85)),
        ));
    }
}

fn spawn_vitals(commands: &mut Commands) {
    // Vitals, top left.
    let bar = |parent: &mut ChildSpawnerCommands, label: &str, color: Color, fill: Entity| {
        parent
            .spawn(Node {
                column_gap: px(6),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Text::new(label),
                    font(12.0),
                    TextColor(color),
                    Node {
                        width: px(26),
                        ..default()
                    },
                ));
                row.spawn((
                    Node {
                        width: px(160),
                        height: px(8),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                    BorderColor::all(color.with_alpha(0.6)),
                ))
                .add_child(fill);
            });
    };
    let fill = |commands: &mut Commands, color: Color| {
        commands
            .spawn((
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(color),
            ))
            .id()
    };
    let health = fill(commands, HEALTH);
    commands.entity(health).insert(HealthFill);
    let energy = fill(commands, CYAN);
    commands.entity(energy).insert(EnergyFill);
    let food = fill(commands, Color::srgb(0.95, 0.65, 0.2));
    commands.entity(food).insert(NeedFill(false));
    let water = fill(commands, Color::srgb(0.3, 0.55, 1.0));
    commands.entity(water).insert(NeedFill(true));
    let stamina = fill(commands, STAMINA);
    commands.entity(stamina).insert(StaminaFill);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                left: px(12),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                padding: UiRect::all(px(6)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            bar(p, "HP", HEALTH, health);
            bar(p, "EN", CYAN, energy);
            bar(p, "FD", Color::srgb(0.95, 0.65, 0.2), food);
            bar(p, "H2O", Color::srgb(0.3, 0.55, 1.0), water);
            bar(p, "ST", STAMINA, stamina);
        });
}

/// The Mk2 helmet's spectrometer reading, under the crosshair.
#[derive(Component)]
struct ScannerLine;

/// What a voxel is made of: name, density and main elements by mass.
fn scan(v: universe_procgen::voxel::Voxel) -> Option<String> {
    let m = universe_procgen::matter::material(v)?;
    let mut parts: Vec<_> = m.composition.to_vec();
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let elements: Vec<String> = parts
        .iter()
        .map(|(r, f)| format!("{} {:.0}%", r.symbol(), f * 100.0))
        .collect();
    Some(format!(
        "{} · {:.0} kg/m³ · {}",
        m.name,
        m.density,
        elements.join(" ")
    ))
}

/// Updates the scanner line when the target changes (Mk2 helmets only).
fn scanner(
    equipment: Res<Equipment>,
    target: Res<crate::interact::Target>,
    world: Res<WorldGen>,
    mut last: Local<(bool, Option<[i32; 3]>)>,
    mut line: Single<&mut Text, With<ScannerLine>>,
) {
    let on = equipment.modules().scanner;
    let cell = target.0.map(|h| h.cell).filter(|_| on);
    if *last == (true, cell) && !equipment.is_changed() {
        return;
    }
    *last = (true, cell);
    let text = cell
        .and_then(|[x, y, z]| scan(world.voxel(x, y, z)))
        .unwrap_or_default();
    if line.0 != text {
        line.0 = text;
    }
}

/// The compass panel; needs an intact helmet.
#[derive(Component)]
struct Compass;

/// Shows or hides what the helmet's hardware can drive.
fn helmet(equipment: Res<Equipment>, mut compass: Query<&mut Visibility, With<Compass>>) {
    let shown = if equipment.modules().compass {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut compass {
        v.set_if_neq(shown);
    }
}

fn spawn_compass(commands: &mut Commands) {
    // Compass and location, top centre.
    commands
        .spawn((
            Compass,
            Node {
                position_type: PositionType::Absolute,
                top: px(12),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                Node {
                    padding: UiRect::axes(px(10), px(4)),
                    ..default()
                },
                BackgroundColor(PANEL),
            ))
            .with_child((Text::default(), font(14.0), TextColor(CYAN), CompassText));
        });
}

fn spawn_hotbar(commands: &mut Commands, atlas: &AtlasImage) {
    // Hotbar, bottom centre.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: px(12),
            width: percent(100),
            justify_content: JustifyContent::Center,
            column_gap: px(4),
            ..default()
        })
        .with_children(|row| {
            for i in 0..SLOTS {
                row.spawn((
                    Node {
                        width: px(SLOT),
                        height: px(SLOT),
                        border: UiRect::all(px(2)),
                        padding: UiRect::all(px(4)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor::all(Color::srgba(0.4, 0.5, 0.6, 0.5)),
                    SlotFrame(i),
                ))
                .with_children(|slot| {
                    slot.spawn((
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        ImageNode {
                            image: atlas.albedo.clone(),
                            rect: Some(AtlasImage::tile_rect(0)),
                            ..default()
                        },
                        Visibility::Hidden,
                        SlotIcon(i),
                    ));
                    slot.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            right: px(2),
                            bottom: px(0),
                            ..default()
                        },
                        Text::default(),
                        font(11.0),
                        TextColor(Color::WHITE),
                        SlotCount(i),
                    ));
                });
            }
        });
}

fn spawn_flash(commands: &mut Commands) {
    // Red flash on damage.
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(HEALTH.with_alpha(0.0)),
        GlobalZIndex(-1),
        DamageFlash {
            last_health: MAX,
            alpha: 0.0,
        },
    ));
}

fn needs(n: Res<crate::needs::Needs>, mut fills: Query<(&mut Node, &NeedFill)>) {
    if n.is_changed() {
        for (mut node, water) in &mut fills {
            node.width = percent(if water.0 { n.water } else { n.food });
        }
    }
}

fn vitals(
    v: Res<Vitals>,
    mut health: Single<&mut Node, (With<HealthFill>, Without<EnergyFill>)>,
    mut energy: Single<&mut Node, (With<EnergyFill>, Without<HealthFill>)>,
) {
    if v.is_changed() {
        health.width = percent(100.0 * v.health / MAX);
        energy.width = percent(100.0 * v.energy / MAX);
    }
}

fn stamina_bar(v: Res<Vitals>, mut bar: Single<&mut Node, With<StaminaFill>>) {
    if v.is_changed() {
        bar.width = percent(100.0 * v.stamina / STAMINA_MAX);
    }
}

fn biome_name(b: Biome) -> &'static str {
    match b {
        Biome::Plains => "PLAINS",
        Biome::Desert => "DESERT",
        Biome::Tundra => "TUNDRA",
        Biome::Glacier => "GLACIER",
        Biome::Jungle => "JUNGLE",
        Biome::Volcanic => "VOLCANIC",
        Biome::CrystalField => "CRYSTAL FIELD",
    }
}

fn heading(
    world: Res<WorldGen>,
    player: Single<&Player>,
    mut text: Single<&mut Text, With<CompassText>>,
) {
    let (point, degrees) = compass(player.yaw);
    let [x, _, z] = player.body.pos.map(|p| p.floor() as i32);
    let w = &world.world;
    let place = if w.in_city(x, z) {
        "CITY"
    } else {
        biome_name(w.planet.biome_at(w.seed, x, z))
    };
    let line = format!(
        "{point:<2} {degrees:03}  |  {place}  |  {:?} world  g {:.0}",
        w.planet.kind, w.planet.gravity
    );
    if text.0 != line {
        text.0 = line;
    }
}

fn hotbar(
    inventory: Res<Inventory>,
    mut frames: Query<(&SlotFrame, &mut BorderColor)>,
    mut icons: Query<(&SlotIcon, &mut ImageNode, &mut Visibility)>,
    mut counts: Query<(&SlotCount, &mut Text)>,
) {
    if !inventory.is_changed() {
        return;
    }
    for (slot, mut border) in &mut frames {
        *border = if slot.0 == inventory.selected {
            BorderColor::all(MAGENTA)
        } else {
            BorderColor::all(Color::srgba(0.4, 0.5, 0.6, 0.5))
        };
    }
    for (slot, mut image, mut visibility) in &mut icons {
        *visibility = match inventory.hotbar[slot.0] {
            Some(Item::Block(v)) => {
                image.rect = Some(AtlasImage::tile_rect(v.0));
                Visibility::Inherited
            }
            _ => Visibility::Hidden,
        };
    }
    for (slot, mut text) in &mut counts {
        text.0 = match inventory.hotbar[slot.0] {
            None => String::new(),
            Some(Item::Tool(t)) => tool_glyph(t).to_owned(),
            Some(Item::Weapon(a)) => a.id()[..3].to_uppercase(),
            Some(item @ (Item::Ration | Item::Flask | Item::Ammo)) => {
                let tag = match item {
                    Item::Ration => "FD",
                    Item::Flask => "H2O",
                    _ => "AM",
                };
                format!("{tag} {}", inventory.cargo.count(item))
            }
            Some(item) => inventory.cargo.count(item).to_string(),
        };
    }
}

/// Short label for a tool in a hotbar slot.
fn tool_glyph(tool: Tool) -> &'static str {
    match tool {
        Tool::Hands => "",
        Tool::Shovel => "SHV",
        Tool::Pickaxe => "PCK",
        Tool::Drill => "DRL",
        Tool::Manipulator => "PLS",
    }
}

fn damage_flash(
    time: Res<Time>,
    v: Res<Vitals>,
    mut flash: Single<(&mut DamageFlash, &mut BackgroundColor)>,
) {
    let (state, color) = &mut *flash;
    if v.health < state.last_health {
        state.alpha = 0.35;
    }
    state.last_health = v.health;
    state.alpha = (state.alpha - time.delta_secs() * 0.8).max(0.0);
    color.0 = HEALTH.with_alpha(state.alpha);
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_procgen::voxel::Voxel;

    #[test]
    fn the_scanner_reads_composition() {
        let line = scan(Voxel::BASALT).expect("basalt is a material");
        assert!(line.starts_with("basalt"), "{line}");
        assert!(line.contains("kg/m³") && line.contains("Fe"), "{line}");
        assert_eq!(scan(Voxel::AIR), None);
    }
}
