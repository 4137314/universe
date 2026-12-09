# Wreck Repair (survival loop, stage 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans.

**Goal:** A new survivor wakes beside the wreck of their own ship. It has six components: hull, reactor, nozzle, propellant tank, avionics and life support. Some are damaged and some destroyed, as drawn from the seed. Each repair needs real knowledge, materials, and a station placed by the wreck. Once every component works, the wreck becomes the survivor's ship, which fuels with hydrogen and flies with the existing launch flow. New worlds no longer sell ships.

**Spec:** `docs/superpowers/specs/2026-12-09-survival-loop-design.md`: §6, and stage 4 of §9.

## Scope rulings

- **The wreck is an entity**, not voxels. It reuses the shuttle model, lying on its side and scorched, and it is placed beside the crash spawn. This keeps world generation, and the peers' shared world, unchanged. A per-survivor wreck needs no protocol change, because its state lives in the survivor's save.
- **The wreck log is folded into the opening line and the memories** (stage 2): the first memory names the ship and its captain. A separate log voxel is left out.
- **The "ship computer" HUD module** is the existing boarding screen (`B`). It becomes available when the repaired wreck becomes an owned ship.
- **Repairs happen at the wreck**, in a Ship pane of the `Tab` screen, shown only within 10 m of it.

## Interfaces

```rust
// procgen wreck.rs
pub enum Part { Hull, Reactor, Nozzle, Tank, Avionics, LifeSupport }   // ALL, id() "hull"…, name()
pub enum Condition { Ok, Damaged, Destroyed }                          // serde lowercase
pub struct Wreck { pub parts: [Condition; 6] }                         // serde
impl Wreck { pub fn generate(seed: Seed) -> Wreck; pub fn whole(&self) -> bool; }
pub struct Repair { pub id: String /* "repair:hull" */, pub station: Station, pub inputs: Vec<(Resource, f32)> }
pub fn repair(part: Part, c: Condition) -> Option<Repair>;            // None if Ok; Destroyed = 2× inputs at the Fabricator, Damaged at the Workbench
// craft.rs
impl Cargo { pub fn pay(&mut self, station: Station, inputs: &[(Resource, f32)], stations: &[Station]) -> Result<(), CraftError>; }
// knowledge.rs
impl Mind { pub fn can_repair(&self, graph: &Graph, repair_id: &str) -> bool; }
// client
WorldState { #[serde(default)] pub wreck: Option<SavedWreck> }  // SavedWreck { wreck: Wreck, pos: [f64; 3] }
pub fn can_buy_in(generation: u8, rank: Rank, credits: f32) -> Result<(), &'static str>; // gen >= 2: "nobody builds ships any more"
```

**Repair data** (when Damaged; Destroyed doubles every input):

| part | node | inputs (kg) |
|------|------|-------------|
| hull | machining | Al 6, Fe 1 |
| tank | machining | Al 4, Cu 0.2 |
| reactor | electric_motors | Fe 3, Cu 1.5, Si 0.5 |
| nozzle | plasma | Fe 4, Cu 0.5, C 0.2 |
| avionics | computing | Si 0.4, Cu 0.3, Al 0.3 |
| life_support | cultivation | C 2, Si 0.5, Al 1, H2O 5 |

**`Wreck::generate`:**
- Use `seed.derive("wreck").rng()`.
- Each part is Ok with probability 0.25, Damaged 0.5, Destroyed 0.25.
- If every part came out Ok, the reactor is Damaged. If every part came out broken, the hull is Ok.

## Tasks

### Task 1: wreck model, data and gating (procgen)

- **Tests:**
  - `wrecks_are_never_whole_nor_scrap` (seeds 0..256);
  - `wrecks_are_seeded`;
  - `destroyed_costs_double_at_the_fabricator`;
  - `every_repair_is_unlocked` (graph data);
  - `repairs_need_their_knowledge`;
  - `paying_spends_and_checks_stations`;
  - `ok_parts_need_no_repair`.
- Then RED, implement (the node data gains `unlocks.repairs`), GREEN.
- Commit `feat(wreck): the ship you crashed in, and what fixing it takes`.

### Task 2: client

- **Fresh world** (the `CrashStart` spawn): `SavedWreck { wreck: Wreck::generate(seed), pos: spawn + (4, 0, 3) on the surface }`.
- **Arrivals** clear `wreck`.
- **Model:** the wreck model is the shuttle meshes, rotated 80° about Z, with a scorched material.
- **Ship pane:** within 10 m, `n` cycles to it. Each row shows the part, its condition and the repair bill, or "needs <node title>". `Enter` repairs when `can_repair`, the station is near (`stations_near`) and `pay` succeeds.
- **The last repair** pushes `OwnedShip { name: story.ship, world: session.name, pos: Some(wreck pos), hydrogen: 0 }`, clears `wreck`, and posts "The <ship> is whole again…".
- **Dialogue `5`** uses `can_buy_in(session.generation, …)`.
- **Tests:**
  - `old_saves_have_no_wreck`;
  - `arrivals_leave_the_wreck_behind`;
  - `new_worlds_sell_no_ships`.
- Live check, then commit `feat(survival): repair the wreck and fly it`.
