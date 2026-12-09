//! What the player carries: resources by mass in the suit's cargo, items
//! (tools, blocks, stations) by count, and a hotbar of items to place.

use bevy::prelude::Resource;
use universe_procgen::craft::{Cargo, Item};
use universe_procgen::matter::{self, Resource as Element};
use universe_procgen::voxel::Voxel;

pub const SLOTS: usize = 9;

#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct Inventory {
    pub cargo: Cargo,
    /// Item shown in each hotbar slot (filled as items are obtained).
    pub hotbar: [Option<Item>; SLOTS],
    pub selected: usize,
}

/// Inventory as plain data for save files.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedInventory {
    /// `(resource name, kg)`.
    pub resources: Vec<(String, f32)>,
    /// `(item id, count)`.
    pub items: Vec<(String, u32)>,
    /// Item id per hotbar slot, `""` for empty.
    pub hotbar: Vec<String>,
}

/// What digging a voxel gave the player.
#[derive(Debug, Clone, PartialEq)]
pub enum Dug {
    /// Resources stored, and kg that did not fit.
    Resources {
        kept: Vec<(Element, f32)>,
        lost: f32,
    },
    /// A station or other item, picked up whole.
    Item(Item),
}

impl Inventory {
    /// Collects what digging `voxel` yields.
    pub fn dig(&mut self, voxel: Voxel) -> Dug {
        let station = [Voxel::WORKBENCH, Voxel::FURNACE, Voxel::FABRICATOR].contains(&voxel);
        if station {
            let item = Item::Block(voxel);
            self.cargo.give(item, 1);
            self.refresh_hotbar();
            return Dug::Item(item);
        }
        let mut kept = Vec::new();
        let mut lost = 0.0;
        for (r, kg) in matter::yields(voxel) {
            let fit = self.cargo.store(r, kg);
            lost += kg - fit;
            if fit > 0.0 {
                kept.push((r, fit));
            }
        }
        Dug::Resources { kept, lost }
    }

    /// A test kit (`--sandbox`): every weapon on the hotbar, ammunition, the
    /// best tools, food, water, stations and a little of every resource.
    pub fn sandbox_kit(&mut self) {
        use universe_procgen::ballistics::Arm;
        use universe_procgen::matter::Tool;
        let tools = [Tool::Shovel, Tool::Pickaxe, Tool::Drill, Tool::Manipulator];
        let stations = [Voxel::WORKBENCH, Voxel::FURNACE, Voxel::FABRICATOR];
        for arm in Arm::ALL {
            self.cargo.give(Item::Weapon(arm), 1);
        }
        self.cargo.give(Item::Ammo, 200);
        for t in tools {
            self.cargo.give(Item::Tool(t), 1);
        }
        for v in stations {
            self.cargo.give(Item::Block(v), 1);
        }
        self.cargo.give(Item::Ration, 5);
        self.cargo.give(Item::Flask, 5);
        for r in Element::ALL {
            self.cargo.store(r, 2.0);
        }
        let held = Arm::ALL
            .into_iter()
            .map(Item::Weapon)
            .chain([Item::Tool(Tool::Drill), Item::Tool(Tool::Manipulator)])
            .chain([Item::Block(Voxel::WORKBENCH), Item::Ration, Item::Flask]);
        for (slot, item) in self.hotbar.iter_mut().zip(held) {
            *slot = Some(item);
        }
    }

    /// Puts every carried item on the hotbar (if there is room) and clears
    /// slots whose item ran out.
    pub fn refresh_hotbar(&mut self) {
        for slot in &mut self.hotbar {
            if slot.is_some_and(|item| self.cargo.count(item) == 0) {
                *slot = None;
            }
        }
        let carried: Vec<Item> = self.cargo.items.keys().copied().collect();
        for item in carried {
            if self.hotbar.contains(&Some(item)) {
                continue;
            }
            if let Some(free) = self.hotbar.iter_mut().find(|s| s.is_none()) {
                *free = Some(item);
            }
        }
    }

    /// The block in the selected slot, if any is left.
    #[must_use]
    pub fn selected_block(&self) -> Option<Voxel> {
        match self.hotbar[self.selected]? {
            Item::Block(v) if self.cargo.count(Item::Block(v)) > 0 => Some(v),
            _ => None,
        }
    }

    /// Takes one of the selected block, to place it.
    pub fn take_selected(&mut self) -> Option<Voxel> {
        let v = self.selected_block()?;
        self.cargo.take(Item::Block(v));
        self.refresh_hotbar();
        Some(v)
    }

    /// Moves the selection by `delta` slots, wrapping around.
    pub fn scroll(&mut self, delta: i32) {
        self.selected = (self.selected as i32 + delta).rem_euclid(SLOTS as i32) as usize;
    }

    #[must_use]
    pub fn to_saved(&self) -> SavedInventory {
        SavedInventory {
            resources: self
                .cargo
                .resources
                .iter()
                .map(|(r, &kg)| (r.name().to_owned(), kg))
                .collect(),
            items: self.cargo.items.iter().map(|(i, &n)| (i.id(), n)).collect(),
            hotbar: self
                .hotbar
                .iter()
                .map(|s| s.map_or_else(String::new, Item::id))
                .collect(),
        }
    }

    /// Rebuilds from a save, skipping unknown entries and clamping to capacity.
    #[must_use]
    pub fn from_saved(saved: &SavedInventory) -> Self {
        let mut inv = Self::default();
        for (name, kg) in &saved.resources {
            if let Some(r) = Element::parse(name)
                && kg.is_finite()
            {
                inv.cargo.store(r, *kg);
            }
        }
        for (id, n) in &saved.items {
            if let Some(item) = Item::parse(id) {
                inv.cargo.give(item, *n);
            }
        }
        for (slot, id) in inv.hotbar.iter_mut().zip(&saved.hotbar) {
            *slot = Item::parse(id).filter(|&i| inv.cargo.count(i) > 0);
        }
        inv.refresh_hotbar();
        inv
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sandbox_kit_arms_the_hotbar() {
        use universe_procgen::ballistics::Arm;
        let mut inv = super::Inventory::default();
        inv.sandbox_kit();
        for (slot, arm) in Arm::ALL.iter().enumerate() {
            assert_eq!(inv.hotbar[slot], Some(Item::Weapon(*arm)));
            assert_eq!(inv.cargo.count(Item::Weapon(*arm)), 1);
        }
        assert!(inv.cargo.count(Item::Ammo) >= 100);
        assert_eq!(
            inv.cargo
                .count(Item::Tool(universe_procgen::matter::Tool::Drill)),
            1
        );
        assert!(
            inv.cargo.mass() <= inv.cargo.capacity,
            "the suit is not overloaded"
        );
    }

    use super::*;
    use universe_procgen::matter::Tool;

    #[test]
    fn digging_stores_the_yield() {
        let mut inv = Inventory::default();
        let Dug::Resources { kept, lost } = inv.dig(Voxel::ICE) else {
            panic!("ice is not an item");
        };
        assert_eq!(kept.len(), 1);
        assert!(lost.abs() < 1e-6);
        assert!((inv.cargo.kg(Element::Water) - 917.0 * matter::SAMPLE).abs() < 1e-3);
    }

    #[test]
    fn a_full_suit_loses_the_excess() {
        let mut inv = Inventory::default();
        inv.cargo.capacity = 1.0;
        let Dug::Resources { lost, .. } = inv.dig(Voxel::ICE) else {
            panic!();
        };
        assert!((lost - (9.17 - 1.0)).abs() < 1e-3, "{lost}");
    }

    #[test]
    fn stations_are_picked_up_whole() {
        let mut inv = Inventory::default();
        assert_eq!(
            inv.dig(Voxel::FURNACE),
            Dug::Item(Item::Block(Voxel::FURNACE))
        );
        assert_eq!(inv.cargo.count(Item::Block(Voxel::FURNACE)), 1);
        assert_eq!(inv.hotbar[0], Some(Item::Block(Voxel::FURNACE)));
    }

    #[test]
    fn hotbar_follows_items() {
        let mut inv = Inventory::default();
        inv.cargo.give(Item::Tool(Tool::Pickaxe), 1);
        inv.cargo.give(Item::Block(Voxel::GLASS), 2);
        inv.refresh_hotbar();
        assert!(inv.hotbar.contains(&Some(Item::Tool(Tool::Pickaxe))));
        let glass = inv
            .hotbar
            .iter()
            .position(|s| *s == Some(Item::Block(Voxel::GLASS)))
            .unwrap();
        inv.selected = glass;
        assert_eq!(inv.take_selected(), Some(Voxel::GLASS));
        assert_eq!(inv.take_selected(), Some(Voxel::GLASS));
        assert_eq!(inv.take_selected(), None);
        assert_eq!(inv.hotbar[glass], None, "empty stacks leave the hotbar");
    }

    #[test]
    fn saves_round_trip_and_reject_junk() {
        let mut inv = Inventory::default();
        inv.dig(Voxel::PANEL);
        inv.cargo.give(Item::Tool(Tool::Drill), 1);
        inv.refresh_hotbar();
        let back = Inventory::from_saved(&inv.to_saved());
        assert_eq!(back.cargo, inv.cargo);
        assert_eq!(back.hotbar, inv.hotbar);
        let junk = SavedInventory {
            resources: vec![("unobtainium".into(), 5.0), ("iron".into(), 1e9)],
            items: vec![("tool:lightsaber".into(), 1)],
            hotbar: vec!["block:14".into(); 20],
        };
        let j = Inventory::from_saved(&junk);
        assert!(j.cargo.mass() <= j.cargo.capacity + 1e-3);
        assert!(j.cargo.items.is_empty());
        assert!(j.hotbar.iter().all(Option::is_none));
    }
}
