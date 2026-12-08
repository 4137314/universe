//! Survival inventory: mined blocks go in, placed blocks come out.

use universe_procgen::voxel::{MATERIALS, Voxel};

/// Hotbar slots, in key order `1`–`9`.
pub const SLOTS: usize = 9;
/// Most blocks one slot holds.
pub const STACK: u32 = 999;

/// Block counts per material and the selected hotbar slot.
#[derive(bevy::prelude::Resource, Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    counts: [u32; MATERIALS],
    /// Material shown in each hotbar slot (filled as new materials are mined).
    pub hotbar: [Voxel; SLOTS],
    pub selected: usize,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            counts: [0; MATERIALS],
            hotbar: [Voxel::AIR; SLOTS],
            selected: 0,
        }
    }
}

impl Inventory {
    /// Adds a mined block; returns false if it could not be stored.
    pub fn add(&mut self, voxel: Voxel) -> bool {
        let i = usize::from(voxel.0);
        if voxel == Voxel::AIR || voxel == Voxel::LAVA || i >= MATERIALS || self.counts[i] >= STACK
        {
            return false;
        }
        if !self.hotbar.contains(&voxel) {
            let Some(free) = self.hotbar.iter().position(|&v| v == Voxel::AIR) else {
                return false;
            };
            self.hotbar[free] = voxel;
        }
        self.counts[i] += 1;
        true
    }

    /// Takes one block of the selected material, if any is left.
    pub fn take_selected(&mut self) -> Option<Voxel> {
        let voxel = self.hotbar[self.selected];
        let count = self.counts.get_mut(usize::from(voxel.0))?;
        if voxel == Voxel::AIR || *count == 0 {
            return None;
        }
        *count -= 1;
        Some(voxel)
    }

    #[must_use]
    pub fn count(&self, voxel: Voxel) -> u32 {
        self.counts.get(usize::from(voxel.0)).copied().unwrap_or(0)
    }

    /// Moves the selection by `delta` slots, wrapping around.
    pub fn scroll(&mut self, delta: i32) {
        self.selected = (self.selected as i32 + delta).rem_euclid(SLOTS as i32) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mining_fills_slots_in_order() {
        let mut inv = Inventory::default();
        assert!(inv.add(Voxel::ROCK));
        assert!(inv.add(Voxel::NEON));
        assert!(inv.add(Voxel::ROCK));
        assert_eq!(inv.hotbar[..3], [Voxel::ROCK, Voxel::NEON, Voxel::AIR]);
        assert_eq!(inv.count(Voxel::ROCK), 2);
    }

    #[test]
    fn placing_consumes_the_selection() {
        let mut inv = Inventory::default();
        assert_eq!(inv.take_selected(), None);
        inv.add(Voxel::GLASS);
        assert_eq!(inv.take_selected(), Some(Voxel::GLASS));
        assert_eq!(inv.take_selected(), None, "only one was mined");
        assert_eq!(inv.hotbar[0], Voxel::GLASS, "the slot keeps its material");
    }

    #[test]
    fn air_and_lava_cannot_be_carried() {
        let mut inv = Inventory::default();
        assert!(!inv.add(Voxel::AIR));
        assert!(!inv.add(Voxel::LAVA));
        assert_eq!(inv.hotbar, [Voxel::AIR; SLOTS]);
    }

    #[test]
    fn stacks_and_slots_are_bounded() {
        let mut inv = Inventory::default();
        for _ in 0..STACK {
            assert!(inv.add(Voxel::SAND));
        }
        assert!(!inv.add(Voxel::SAND), "stack full");
        for m in 1..=SLOTS as u8 {
            inv.add(Voxel(m));
        }
        let tenth = Voxel(SLOTS as u8 + 1);
        assert!(!inv.add(tenth), "no free slot for a tenth material");
    }

    #[test]
    fn scrolling_wraps() {
        let mut inv = Inventory::default();
        inv.scroll(-1);
        assert_eq!(inv.selected, SLOTS - 1);
        inv.scroll(2);
        assert_eq!(inv.selected, 1);
    }
}
