# Modular HUD (survival loop, stage 3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** The HUD is equipment. The survivor wakes with a cracked helmet that shows almost nothing. Crafting a Mk1 helmet, a Mk2 helmet and a wrist computer, each gated by real knowledge, adds HUD modules: compass and status, a material scanner, knowledge progress, the memories log, and reading data drives and terminals.

**Architecture:**
- **Engine-free (`universe-procgen`):**
  - a `Gear` item kind and its recipes in `craft.rs`;
  - four new knowledge nodes;
  - a pure `hud::modules(helmet, wrist) -> Modules` capability table.
- **Client:**
  - crafting gear equips it if it is better than what is worn;
  - `Equipment` (helmet and wrist) is saved;
  - HUD systems and `Tab` panes are gated by `Modules`;
  - Mk2 adds a scanner line;
  - the wrist computer unlocks drives and terminals in the study system.

**Spec:** `docs/superpowers/specs/2026-12-09-survival-loop-design.md`: §5, and stage 3 of §9.

## Global Constraints

- **Determinism and saves:**
  - legacy (`Helmet::Intact`) keeps every module;
  - new fields use `#[serde(default)]`;
  - the item ids `gear:helmet_mk1`, `gear:helmet_mk2` and `gear:wrist_computer` round-trip through `Item::id`/`Item::from_id`.
- **True science:** the new node summaries are true, with sources. The gear bills of materials are plausible real masses.
- **No per-frame writes:** HUD gating uses `set_if_neq`. The scanner line updates only when the target cell changes.
- **Gates:** fmt, typos, clippy `-D warnings`, nextest, taplo, doc, deny.

## Scope rulings

- **One capability table, not one plugin per module.** `Modules` is a pure struct of flags that existing systems read. It is cheaper and testable; separate plugins add nothing at this size.
- **The 3D survivor preview in the inventory** (render-to-texture) is deferred to the rendering project. The wrist computer's inventory stays the existing text cargo list.
- **The knowledge pane stays available with the cracked helmet**, because it is the survivor's own mind. Without a wrist computer it shows titles only: no progress numbers, no summaries on `Enter`. The memories pane needs the wrist computer; before that, only the newest memory line shows in the HUD news.
- **The regional and system maps** belong to the ship computer (stage 4).
- **Equipping happens when crafting.** A crafted helmet replaces a worse one; the worse one is discarded. A worse or equal helmet stays in cargo, as does a second wrist computer.

## Review Focus

1. **Legacy and old saves:** every module is on, and Mk1 is never "worse than" Intact (rank Cracked < Mk1 < Mk2 < Intact). Test: `legacy_has_every_module`.
2. **A cracked start can reach every gear piece** by doing: the gear nodes have `learn_by` actions that are possible. The existing `every_start_reaches_every_node` covers this once the nodes are added.
3. **Downgrades.** Crafting Mk1 while wearing Mk2 must not downgrade. Test: `equipping_never_downgrades`.
4. **Old saves without `wrist`** load as no wrist, which is fine because legacy uses `Intact`.
5. **Drives and terminals** read only with a wrist computer (or legacy). Test: `reading_needs_the_right_gear` (pure `can_read(kind, modules)`).

---

### Task 1: Gear items, nodes, capability table

**Files:**
- `crates/universe-procgen/src/craft.rs`
- `crates/universe-procgen/src/hud.rs` (new)
- `crates/universe-procgen/src/knowledge.rs` (`DOMAINS` gains `"computing"`)
- `assets/knowledge/optics.toml`, `electronics.toml`, `computing.toml` (new)

**Interfaces:**
```rust
pub enum Gear { HelmetMk1, HelmetMk2, WristComputer }       // craft.rs; Item::Gear(Gear); ids gear:helmet_mk1 …
pub enum Helmet { Intact, Cracked, Mk1, Mk2 }                // moved to procgen hud.rs (serde lowercase), Default Intact; rank()
pub struct Modules { pub compass: bool, pub status: bool, pub scanner: bool, pub progress: bool, pub memories: bool, pub drives: bool }
pub fn modules(helmet: Helmet, wrist: bool) -> Modules;
pub fn can_read(kind: artefact::Kind, m: Modules) -> bool;   // Book always; Drive/Terminal need m.drives; Device false
```
- **Recipes** (all at the Fabricator):
  - Mk1: Al 1.2, Si 0.4, Cu 0.05;
  - Mk2: Al 1.3, Si 0.6, Cu 0.1, Ne 0.01;
  - wrist computer: Al 0.15, Si 0.05, Cu 0.03, Fe 0.02.
- **`modules` table:**

| | compass | status | scanner | progress | memories | drives |
|-|-|-|-|-|-|-|
| Cracked | – | – | – | wrist | wrist | wrist |
| Mk1 | ✓ | ✓ | – | wrist | wrist | wrist |
| Mk2 | ✓ | ✓ | ✓ | wrist | wrist | wrist |
| Intact | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |

- **New nodes:**

| id | domain | requires | unlocks | learn_by | xp |
|---|---|---|---|---|---|
| lenses | optics | glassmaking | – | craft block:7 2; dig quartz crystal 1 | 6 |
| displays | electronics | semiconductors, lenses | gear:helmet_mk1 | craft block:8 1; dig terminal 2 | 6 |
| spectroscopy | optics | displays, gas_discharge | gear:helmet_mk2 | craft gear:helmet_mk1 2; dig neon tube 1 | 6 |
| computing | computing | semiconductors | gear:wrist_computer | craft block:20 1; dig data drive 2 | 8 |

- [ ] **Step 1: Failing tests:**
  - `gear_ids_round_trip`;
  - `legacy_has_every_module`;
  - `cracked_shows_nothing_extra`;
  - `reading_needs_the_right_gear`;
  - `helmet_ranks`.
  - Update `embedded_graph_is_valid` to 24 nodes. The existing coverage and reachability tests must pass with the gear recipes.
- [ ] **Step 2–4:** RED, implement, GREEN (`cargo test -p universe-procgen`).
- [ ] **Step 5:** commit `feat(hud): gear and the knowledge that builds it`.

### Task 2: Equipment in the client

**Files:** `crates/universe-client/src/{knowledge.rs, save.rs, session.rs, ships.rs, crafting.rs, hud.rs, interact.rs, inventory.rs (sandbox kit), menu.rs}`

**Interfaces:**
```rust
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Equipment { pub helmet: Helmet, #[serde(default)] pub wrist: bool }
impl Equipment { pub fn modules(self) -> Modules; pub fn equip(&mut self, gear: Gear) -> bool; } // true if worn (better helmet / first wrist)
```
- **Save:** `WorldState.helmet` stays as it is, for compatibility. Add `#[serde(default)] wrist: bool`.
- **Session, Saver and `carry_over`** move both fields.
- **Crafting.** After a successful craft whose output is `Item::Gear(g)`: if `equipment.equip(g)`, take the item out of cargo, post "Equipped <name>", and refresh the hotbar.
- **HUD:**
  - compass and status are gated by `modules.compass` and `modules.status`;
  - Mk2 adds a scanner line under the crosshair: `"<material> · <density> kg/m³ · <composition symbols>"`, for the targeted voxel, updated only when the target cell changes;
  - the knowledge pane hides progress and summaries without `progress`;
  - the memories pane is skipped in the `n` cycle without `memories`.
- **Study:** drives and terminals read when `can_read`. A terminal also drains 5 energy (EN vital).
- **The `--sandbox` kit** wears Intact (it already sets legacy).

- [ ] **Step 1: Failing tests:**
  - `equipping_never_downgrades`;
  - `the_first_wrist_computer_is_worn`;
  - `old_saves_have_no_wrist`;
  - `arrivals_keep_their_mind` asserts `wrist`.
- [ ] **Step 2–4:** RED, implement, GREEN (workspace), clippy clean.
- [ ] **Step 5:** commit `feat(hud): wear what you craft; the HUD follows the helmet and wrist computer`.
