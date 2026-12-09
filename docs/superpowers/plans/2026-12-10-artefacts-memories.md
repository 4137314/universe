# Artefacts and Memories (survival loop, stage 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** New worlds have ruined cities, with books, data drives, devices and terminals lying at street level. Studying an artefact teaches real knowledge, and key discoveries bring back seeded memories of the accident, which point at what to do next.

**Architecture:**
- **World generation** (`universe-procgen`):
  - It gains a `generation` input: 1 means today's intact cities, 2 means ruins plus artefacts.
  - Generation 2 dims the neon, breaks windows and places artefact voxels on sidewalks and plazas.
  - Which node an artefact teaches is a pure function of `(seed, cell)`.
- **Memories:** fragments in `assets/knowledge/memories.toml`. Each is tied to a node, and its slots are filled from the seed. Which fragments the survivor has is derived from the known nodes, so nothing new is saved.
- **Client:** holding `E` on an artefact studies it. Devices are dismantled by digging them with a workbench within reach. `n` cycles the `Tab` screen through Crafting, Knowledge and Memories.

**Spec:** `docs/superpowers/specs/2026-12-09-survival-loop-design.md`: §3, §4, "Decisions settled after the builder check", and stage 2 of §9.

## Global Constraints

- Generation is deterministic from `Seed`. Generation 1 output must be **bit-identical** to today's, because saved edits are diffs against it.
- The topic of a generation-1 world keeps its exact string `universe/v{P}/world/{seed:016x}`. Generation 2 appends `/g2`, so peers on different generations never share a world.
- **Voxel ids:** `BOOK = 21`, `DRIVE = 22`, `DEVICE = 23`, `TERMINAL = 24`; `MATERIALS = 25`.
- **Saves:** `WorldState` gains `#[serde(default = "one")] generation: u8`. New worlds are 2. Arrivals copy the departing world's generation.
- **No per-frame cost** on the low preset: studying runs only while `E` is held on an artefact.
- **Text:** fragment texts are first person and end on a goal. Every artefact summary shown is the node's true summary.
- **Gates:** fmt, typos, clippy `-D warnings`, nextest, taplo, doc `-D warnings`, deny.

## Scope rulings

- **Towers are solid voxels**, so artefacts lie at street level (sidewalks and plazas at `ground + 1`), not "inside" the ruins. Real interiors come with the Blender kit.
- **Ruins are minimal:**
  - lane markers are dark (asphalt);
  - in towers, 9 neon bands in 10 become panel;
  - about 1 window pane in 4 is broken (air).
  - Dark-window textures are left to the rendering design.
- **Data drives and terminals** need a wrist computer, which is stage 3. Until then studying them says so, and they teach nothing.
- **The wreck log** belongs to the wreck, which is stage 4.

## Review Focus

1. **Generation 1 must not change.** Old worlds keep the same voxels, chunk for chunk. Test: `generation_one_is_unchanged` compares against `WorldParams::new` (sample chunks, several seeds).
2. **Study before prerequisites.** Studying an artefact whose prerequisites are missing keeps full notes, and the node completes when they arrive. Test: `studying_without_prerequisites_keeps_notes`.
3. **A device with no workbench nearby** must not be destroyed: no dig, plus a message. Test: `devices_need_a_workbench` (pure `may_dismantle`).
4. **Legacy minds** learn nothing from artefacts and show every memory. Tests: `legacy_studies_nothing`, `legacy_remembers_everything`.
5. **Old edit files** (v1, materials < 21) still decode, and a decoder rejects ids ≥ 25. Covered by the existing `edits` tests and `MATERIALS`.

---

### Task 1: Generation input, ruins, artefact placement

**Files:** `crates/universe-procgen/src/{voxel.rs, city.rs, matter.rs, texture.rs, artefact.rs (new), lib.rs}`, `crates/universe-net/src/protocol.rs`

**Interfaces (produced):**
```rust
// voxel.rs
pub const BOOK: Voxel = Voxel(21); pub const DRIVE: Voxel = Voxel(22);
pub const DEVICE: Voxel = Voxel(23); pub const TERMINAL: Voxel = Voxel(24);
pub const MATERIALS: usize = 25;
// city.rs
pub struct WorldParams { pub seed, pub planet, pub terrain, pub city, pub generation: u8 }
impl WorldParams { pub fn new(seed) -> Self /* generation 1 */; pub fn with_generation(seed: Seed, generation: u8) -> Self; }
// artefact.rs
pub enum Kind { Book, Drive, Device, Terminal }
pub fn kind(v: Voxel) -> Option<Kind>;
pub fn teaches(graph: &Graph, seed: Seed, cell: [i32; 3]) -> &str; // node id: non-survival, tier >= 1, by seed.derive("artefact").derive_coords(cell)
pub fn study_seconds(k: Kind) -> f32; // Book 6, Drive 4, Terminal 8, Device 0 (dismantled instead)
// protocol.rs
pub fn world_topic(seed: u64, generation: u8) -> String; // gen <= 1: unchanged string; else + "/g{generation}"
```

**Placement** (generation ≥ 2 only):
- A `Sidewalk` column (sidewalks and plazas) gets an artefact at `y = ground + 1` when `seed.derive("artefacts").derive_coords([x, 0, z]).rng().next_f32() < 0.006`.
- The kind is drawn from the next value `k`: Book if `k < 0.45`, Device if `< 0.80`, Drive if `< 0.95`, else Terminal.

**Materials** (`matter.rs` `built`): give each a real material with density, Mohs hardness and ucs below `LOOSE`, so hands can take them:
- book: paper (cellulose) → carbon;
- drive: aluminium casing + silicon;
- device: steel, copper and aluminium;
- terminal: aluminium, silicon and glass.

**Textures:** a 16x16 tile each:
- book: a stack of coloured spines;
- drive: a dark slab with a cyan LED;
- device: a grey housing with copper coils;
- terminal: a dark screen with a dim green glow (emissive).

- [ ] **Step 1: Failing tests:**
  - `generation_one_is_unchanged`: `WorldParams::with_generation(s, 1)` equals `WorldParams::new(s)`, and their chunks are equal for 4 seeds × 6 chunks.
  - `ruins_have_artefacts_and_fewer_lights`: over seeds 1..=8 with generation 2 and `columns()`, some column has an artefact at `surface + 1` (or at the surface for sidewalks), and the count of NEON voxels across sampled tower columns is below the generation-1 count.
  - `artefacts_teach_real_nodes`: for 64 cells, `teaches` returns a node that exists, is not survival, and has tier ≥ 1, and it is the same twice.
  - `artefact_materials_dig_by_hand`: `dig_time(Tool::Hands, v)` is `Some` for all 4, and `yields(v)` is non-empty.
  - `topics_separate_generations`: `world_topic(7, 1)` equals the old format, and `world_topic(7, 2) != world_topic(7, 1)`.
  - The existing texture tests pass with `MATERIALS = 25`.
- [ ] **Step 2:** run them; expect compile errors.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** `cargo test -p universe-procgen -p universe-net` passes.
- [ ] **Step 5:** commit `feat(world): ruined cities with artefacts on a new generation; old worlds unchanged`.

### Task 2: Studying, and memories

**Files:** `crates/universe-procgen/src/knowledge.rs`, `crates/universe-procgen/src/memory.rs` (new), `assets/knowledge/memories.toml` (new)

**Interfaces:**
```rust
impl Mind { pub fn study(&mut self, graph: &Graph, id: &str) -> Vec<String>; } // legacy: empty; else note = node.xp, then the same fixed-point completion as act
pub struct Fragment { pub id: String, pub node: String, pub text: String } // text has {ship} {captain} {cause} {crew}
pub struct Memories { /* fragments */ }
impl Memories {
    pub fn embedded() -> &'static Memories;
    pub fn recalled(&self, graph: &Graph, mind: &Mind, seed: Seed) -> Vec<String>; // filled texts of fragments whose node is known, ordered by node tier then file order; legacy: all
}
pub fn opening(seed: Seed) -> String; // "{ship}" slot fill for the opening fragment, used by the client opening line
```
- **Slots** are filled from fixed lists by `seed.derive("story")`:
  - ship names (8);
  - captain names (8);
  - causes (6, real failure modes: micrometeoroid strike on the coolant loop, reactor scram after a pump seizure, navigation drift from a failed star tracker, and so on);
  - crew counts (3–7).
- **Fragments.** Ten of them, tied to: `fire`, `woodworking`, `ore_recognition`, `iron_smelting`, `glassmaking`, `electricity`, `semiconductors`, `machining`, `electric_motors`, `plasma`.
  - Each is one or two sentences in the first person, ending with what to pursue. Example for `electricity`: "...the {ship}'s bus ran at 270 volts; if I can make current again, the ship's computer might wake."
  - The `memory` field of each of those nodes names its fragment, and validation checks the reference.

- [ ] **Step 1: Failing tests:**
  - `studying_without_prerequisites_keeps_notes`: a mind knowing only the survival nodes studies `iron_smelting`; nothing is learnt, and `notes["iron_smelting"] == 8`.
  - `study_completes_when_possible`: studying `woodworking` from survival basics learns it.
  - `legacy_studies_nothing`.
  - `memories_follow_knowledge`: a start mind recalls the `fire` fragment, with its slots filled and no `{` left. After learning `woodworking` it recalls 2 (or more if it was already known).
  - `legacy_remembers_everything`: 10 fragments.
  - `story_is_seeded`: different seeds give different ship names in at least 2 of 16.
  - `every_memory_names_a_real_fragment`: graph validation.
- [ ] **Step 2–4:** run (RED), implement, run (GREEN).
- [ ] **Step 5:** commit `feat(knowledge): study artefacts; seeded memories of the accident`.

### Task 3: Client: generation, studying, dismantling, memories pane

**Files:** `crates/universe-client/src/{save.rs, session.rs, ships.rs, network.rs, interact.rs, knowledge.rs, crafting.rs, menu.rs (test helper)}`, `crates/universe-render/src/chunks.rs`

**Interfaces:**
```rust
// render chunks.rs
impl WorldGen { pub fn generated(seed: Seed, generation: u8, edits: Edits) -> Self; } // new/with_edits stay (generation 1)
// client
WorldState { #[serde(default = "one")] pub generation: u8 }
Session { pub generation: u8 }
pub fn may_dismantle(stations: &[Station]) -> bool; // Workbench present
#[derive(Resource, Default)] pub struct Study { pub cell: Option<[i32; 3]>, pub progress: f32 }
```

**Wiring:**
- **`session::begin`.** A loaded save uses `state.generation`, a fresh world uses 2, and the load-error path uses 1. `Session.generation` is set from it, and `Saver::state` writes it. `carry_over` copies `generation`.
- **`network.rs`.** Use `world_topic(session.seed, session.generation)` everywhere.
- **Studying.** A system `study` runs in `InWorld`, while the Talk key is held on a targeted voxel whose `artefact::kind` is a Book, a Drive or a Terminal:
  - Drive and Terminal: show "needs a wrist computer" and stop.
  - Book: progress goes up by `dt / study_seconds`. At 1, call `memory.0.study(graph, teaches(graph, Seed(seed), cell))`, post "Studied: <title> — <summary>", then post any learnt titles (`Remembered:`) and any newly recalled memory fragment.
  - The cell stays, because books are not consumed.
  - Letting go or looking away resets the progress.
  - Progress shows on the dig line, "reading 40%", reusing `Digging::say`.
- **Dismantling.** In `mine_and_place`, before digging a `Device`:
  - with `may_dismantle(stations_near(..))` false: no dig, and "a device: place a workbench next to it to dismantle it";
  - otherwise the dig completes as normal, and then calls `memory.0.study(teaches(..))`.
- **New memories.** `learn` and `study` both post a newly recalled fragment's text: compare the `recalled` count before and after.
- **Memories pane.** `n` cycles Crafting → Knowledge → Memories. The Memories pane lists the `recalled` texts, newest last, with the help line `n crafting`.

- [ ] **Step 1: Failing tests:**
  - `devices_need_a_workbench`: `may_dismantle(&[Hand])` is false, and `may_dismantle(&[Hand, Workbench])` is true.
  - `old_saves_are_generation_one`: extends `old_saves_are_legacy`.
  - `arrivals_keep_their_mind` also asserts `generation`.
- [ ] **Step 2–4:** RED, implement, GREEN; the whole workspace passes and clippy is clean.
- [ ] **Step 5:** live check:
  - `--world a2-test`: walk to a city and find an artefact;
  - hold `E` on a book: knowledge is learnt, and a memory appears in `Tab` → `n` `n`;
  - a copy of an old world still shows intact neon.
  - Delete the test worlds.
- [ ] **Step 6:** commit `feat(survival): study books, dismantle devices, remember the accident`.
