# Knowledge Core (survival loop, stage 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** New worlds start with an amnesiac survivor who knows only survival basics plus a few seeded memories. Every recipe is gated by a data-driven map of real science, and the player recovers that map by doing things and browses it in the `Tab` screen. Old worlds keep everything.

**Architecture:**
- **Engine-free logic** goes in a new `universe-procgen` module, `knowledge`:
  - the graph is loaded from embedded TOML, and validated;
  - a learner state, `Mind`: starting memories, learning by doing, recipe gating;
  - the rows of the knowledge screen;
  - a `crash` module picks the seeded start site.
- **The client** wires them up: save fields, session restore, the dig and craft hooks, crafting filtered by knowledge, a knowledge pane in the `Tab` screen, the cracked-helmet HUD, and the opening line.

**Tech Stack:** Rust 1.97.1, Bevy 0.20.1, serde + toml 1.2 (workspace), `universe_core::Seed`.

**Spec:** `docs/superpowers/specs/2026-12-09-survival-loop-design.md`: §1, §2 (starting memories), §8, and stage 1 of §9.

## Global Constraints

- **Determinism.** Generation derives from `universe_core::Seed` (`derive`, `rng`). Never use thread RNG, wall time or float hashing.
- **Crates.** Engine-free logic lives in `universe-procgen` with unit tests; Bevy code lives in `universe-client`.
- **Saves.** New `WorldState` fields are `#[serde(default)]`. A save without `knowledge` loads as **legacy**: every node is known, now and for nodes added later.
- **Data.** Knowledge data is embedded with `include_str!` from `assets/knowledge/*.toml`. It must not be read from disk at runtime.
- **True science.** Every node `summary` is one or two true sentences, and each node carries a `# source:` comment naming a textbook or encyclopaedia entry. No invented science and no "tech points".
- **No grind.** Node `xp` stays between 3 and 10 actions.
- **Low preset.** Must not get slower: knowledge work happens only on events (dig done, craft done, screen open), never per frame.
- **Keys.** The vim-style keys `j`/`k`/`h`/`l`/`Enter`/`x` keep their meanings in the `Tab` screen.
- **Gates before done:**
  - `cargo fmt --all --check`
  - `typos`
  - `cargo clippy --locked --workspace --all-targets -- -D warnings`
  - `cargo nextest run --workspace` (or `cargo test --workspace`)
  - `taplo fmt --check`
  - `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --workspace`

## Stage-1 scope rulings (from the spec's stage list)

- **No artefacts exist yet** (they are stage 2), so every node in this data set has `xp > 0`. The test `every_node_is_learnable_by_doing` enforces this, and stage 2 relaxes it.
- **Planet composition** (the `requires_any` path choice in spec §2) is parsed and validated now, but no stage-1 node uses it. The planet filter comes with artefact placement.
- **Crash site.** It is `f(world seed)` only. The per-survivor site of spec §6b belongs to the universe and spaceflight design. There is no wreck geometry yet (stage 4), so the opening line does not claim one is visible.
- **The cracked helmet** hides the compass and the status line, and nothing upgrades it until stage 3. This is accepted: new worlds play without a compass until then.

## Review Focus

1. **An old save** (no `knowledge`, no `helmet` fields) must load with every recipe craftable and the full HUD. Tested in Task 3: `old_saves_are_legacy`.
2. **A new world must never be stuck.** From every starting mind (seeds 0..64), doing only the actions that are currently possible must reach every node. Tested in Task 2: `every_start_reaches_every_node`.
3. **Crafting must stay safe when gated.**
   - The cursor must stay in range when the visible list shrinks or is empty.
   - `Enter` on an empty list must not panic.
   - Tested in Task 4: `cursor_is_clamped_to_visible`.
4. **Progress before prerequisites is kept.** XP earned while a node's prerequisites are missing is kept, and completes the node the moment the last prerequisite is learnt, including chains. Tested in Task 2: `notes_complete_when_prerequisites_arrive`.
5. **Arrivals by ship.** Arriving on another planet by ship copies the `WorldState`, so knowledge and helmet carry over, and an arrival never re-rolls the starting memories. Tested in Task 3: `arrivals_keep_their_mind`.

---

### Task 1: Knowledge graph: data, loader, validation

**Files:**
- Create: `crates/universe-procgen/src/knowledge.rs`
- Create: `assets/knowledge/survival.toml`, `materials.toml`, `metallurgy.toml`, `chemistry.toml`, `biology.toml`, `electronics.toml`, `energy.toml`, `optics.toml`
- Modify: `crates/universe-procgen/Cargo.toml` (add `toml.workspace = true`)
- Modify: `crates/universe-procgen/src/lib.rs` (add `pub mod knowledge;`)

**Interfaces:**
- Produces:
  ```rust
  pub struct Node {
      pub id: String,
      pub domain: String,
      pub title: String,
      pub summary: String,
      pub requires: Vec<String>,
      pub requires_any: Vec<String>,
      pub unlocks: Unlocks,
      pub learn_by: Vec<LearnBy>,
      pub xp: u32,
      pub memory: String,
  }
  pub struct Unlocks { pub recipes: Vec<String>, pub hud: Vec<String>, pub repairs: Vec<String> } // all #[serde(default)]
  pub struct LearnBy { pub action: ActionKind, pub what: String, pub xp: u32 }
  #[serde(rename_all = "lowercase")] pub enum ActionKind { Dig, Craft }
  pub struct Graph { /* nodes in file order, plus an id -> index map */ }
  impl Graph {
      pub fn parse(files: &[&str]) -> Result<Graph, GraphError>; // checks: unique ids, every reference resolves, no cycle
      pub fn embedded() -> &'static Graph;                       // std::sync::OnceLock; panics only if the embedded data is invalid (caught by tests)
      pub fn get(&self, id: &str) -> Option<&Node>;
      pub fn nodes(&self) -> &[Node];
      pub fn tier(&self, id: &str) -> u32;                       // 0 if no requires/requires_any, else 1 + max tier of all of them
  }
  pub enum GraphError { Toml(String), Duplicate(String), Unknown { node: String, missing: String }, Cycle(String) } // thiserror
  ```
- `Node`, `Unlocks` and `LearnBy` use `#[serde(deny_unknown_fields)]`, and `memory` and `requires_any` use `#[serde(default)]`.
- Each file has the shape `[[node]] ...`: a top-level struct `File { node: Vec<Node> }`.

**Node set.** Titles, summaries and sources are written by you, and must be true. The ids, edges, unlocks and `learn_by` are fixed as follows (`dig` targets are `Material::name` strings; `craft` targets are `Item::id()` strings):

| id | domain | requires | unlocks recipes | learn_by (action what xp) | xp |
|----|--------|----------|-----------------|---------------------------|----|
| fire | survival | – | – | dig wood 1 | 3 |
| shelter | survival | – | block:10, block:2, block:11 | dig topsoil 1; dig quartz sand 1 | 3 |
| water_filtering | survival | fire | flask | dig water ice 1; dig snow 1 | 3 |
| woodworking | materials | shelter | block:18, block:16 | dig wood 1; dig leaf litter 1 | 6 |
| ore_recognition | metallurgy | fire | – | dig granite 1; dig basalt 1; dig regolith 1 | 6 |
| cultivation | biology | water_filtering | ration | dig moss mat 1; craft flask 2 | 6 |
| ceramics | materials | fire, woodworking | block:19 | craft block:18 2; dig quartz sand 1 | 6 |
| iron_smelting | metallurgy | ore_recognition, ceramics | tool:shovel, tool:pickaxe | craft block:19 3; dig basalt 1 | 8 |
| glassmaking | materials | ceramics | block:7 | dig quartz sand 1; craft block:19 2 | 6 |
| cement | materials | ceramics | block:5 | dig concrete 1; dig granite 1 | 5 |
| propellants | chemistry | fire, iron_smelting | ammo | craft tool:pickaxe 2; dig wood 1 | 6 |
| electricity | electronics | iron_smelting | – | dig aluminium alloy 2; dig neon tube 2; craft tool:pickaxe 1 | 8 |
| semiconductors | electronics | electricity, glassmaking | – | dig quartz crystal 2; craft block:7 1 | 8 |
| machining | materials | iron_smelting, electricity | block:20 | craft tool:pickaxe 2; dig aluminium alloy 1 | 8 |
| electric_motors | electronics | machining | tool:hammer_drill | craft block:20 3 | 6 |
| gas_discharge | energy | semiconductors | block:8, block:6 | dig neon tube 2; craft block:20 1 | 6 |
| plasma | energy | gas_discharge, electric_motors | tool:plasma_manipulator | craft block:8 2; craft tool:hammer_drill 1 | 6 |
| firearms | materials | propellants, machining | weapon:pistol, weapon:rifle | craft ammo 2 | 6 |
| electromagnetism | energy | electric_motors | weapon:coilgun | craft tool:hammer_drill 2 | 6 |
| lasers | optics | gas_discharge, semiconductors | weapon:laser | craft block:8 2; dig quartz crystal 1 | 6 |

- [ ] **Step 1: Write the failing tests** in `knowledge.rs` `mod tests`:
  - `parse_rejects_duplicates_unknown_refs_and_cycles`: three small inline TOML strings give `Err(Duplicate("a"))`, `Err(Unknown{node:"a",missing:"zz"})` and `Err(Cycle(_))` (a requires b, b requires a).
  - `tier_counts_the_longest_prerequisite_chain`: on inline a, b requires a, c requires a and b, the tiers are 0, 1, 2.
  - `embedded_graph_is_valid`: `Graph::embedded().nodes().len() == 20`.
  - `every_recipe_is_unlocked`: every `craft::recipes()` output's `Item::id()` appears in some node's `unlocks.recipes`.
  - `every_unlock_is_a_real_recipe`: every `unlocks.recipes` entry is the id of some recipe.
  - `learn_by_names_real_things`: every `dig` `what` equals some `matter::material(v).name` for `Voxel(0..=255)`, and every `craft` `what` is a recipe id.
  - `every_node_is_learnable_by_doing`: every node has `xp >= 3 && xp <= 10` and a non-empty `learn_by` (stage-1 ruling).
  - `summaries_are_short`: every summary is non-empty and at most 280 characters.
- [ ] **Step 2: Run, expect a FAIL.** `cargo test -p universe-procgen knowledge`: compile error, the module is missing.
- [ ] **Step 3: Implement.** Write the types, `parse` (cycle check by DFS with colouring), `tier` and `embedded()`, which uses `include_str!("../../../assets/knowledge/<file>.toml")` for each file. Write the TOML files from the table, with one `# source:` comment per node.
- [ ] **Step 4: Run, expect a PASS.** `cargo test -p universe-procgen knowledge`, and `taplo fmt --check` passes on the new TOML.
- [ ] **Step 5: Commit.** `feat(knowledge): data-driven map of real science, validated`

### Task 2: The mind: starting memories, learning by doing, gating

**Files:**
- Modify: `crates/universe-procgen/src/knowledge.rs`

**Interfaces:**
- Consumes: `Graph`, `Node`, `ActionKind` from Task 1.
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
  pub struct Mind {
      #[serde(default)] pub legacy: bool,
      #[serde(default)] pub known: BTreeSet<String>,
      #[serde(default)] pub notes: BTreeMap<String, u32>,
  }
  impl Default for Mind { /* legacy() */ }
  impl Mind {
      pub fn legacy() -> Mind;
      pub fn starting(graph: &Graph, seed: Seed) -> Mind;
      pub fn knows(&self, id: &str) -> bool;                 // legacy || known.contains
      pub fn can_craft(&self, graph: &Graph, recipe_id: &str) -> bool; // legacy || some known node unlocks it
      pub fn act(&mut self, graph: &Graph, kind: ActionKind, what: &str) -> Vec<String>; // ids newly learnt, in learn order
      pub fn learnable(&self, graph: &Graph, id: &str) -> bool;     // all requires known && (requires_any empty || any known)
  }
  pub struct Row { pub id: String, pub domain: String, pub title: String, pub state: RowState }
  pub enum RowState { Known, Noted { xp: u32, of: u32 }, Frontier }
  pub fn rows(graph: &Graph, mind: &Mind) -> Vec<Row>;
  ```

**Rules:**
- **`starting`.**
  - It knows every `survival` node.
  - It adds `n` nodes, where `n = 2 + (rng.next_u64() % 2)` and `rng = seed.derive("memories").rng()`.
  - Those `n` are drawn without replacement from the non-survival nodes whose `requires` and `requires_any` are all survival nodes, in file order. Draw by index `rng.next_u64() % remaining`.
  - `legacy = false`.
- **`act`.**
  - A legacy mind returns empty.
  - Otherwise, for every node not known that has a matching `learn_by`, add its xp to `notes[id]`, capped at the node's `xp`.
  - Then loop to a fixed point: every node with `notes >= xp` that is `learnable` becomes known and its note is removed.
- **`rows`.**
  - Every known node is `Known`.
  - A node with a note is `Noted`.
  - A node is `Frontier` if it is not known, has no note, and is learnable.
  - All other nodes are omitted.
  - Rows are sorted by domain in the order survival, materials, metallurgy, chemistry, biology, electronics, energy, optics, then by `tier`, then by `id`.
  - A legacy mind lists every node as `Known`.

- [ ] **Step 1: Write the failing tests:**
  - `starting_is_deterministic_and_seeded`:
    - `Mind::starting(g, Seed(7)) == Mind::starting(g, Seed(7))`;
    - over seeds 0..64, at least two different `known` sets occur;
    - each start knows `fire`, `shelter` and `water_filtering`;
    - each start has 5 or 6 known nodes in total;
    - none is legacy.
  - `doing_teaches`: from a start, call `act(Dig, "basalt")` until `ore_recognition` is learnt. If `ore_recognition` was already a starting memory, use `cultivation` with `Craft, "flask"` instead. It is learnt after exactly `ceil(xp / 1)` calls, and `act` returns `["ore_recognition"]` on that call only.
  - `notes_complete_when_prerequisites_arrive`:
    - start from a mind knowing only `fire` and `shelter`;
    - act `Dig "quartz sand"` 6 times: `ceramics` cannot be learnt yet (no `woodworking`), and its note is capped at 6;
    - learn `woodworking` by `Dig "wood"` until it completes;
    - the call that completes `woodworking` also returns `ceramics`.
  - `every_start_reaches_every_node`: for seeds 0..64, simulate. Repeat until there is no progress: for every node, for every `learn_by` whose action is possible, call `act`. An action is possible when it is `Dig` (any), or `Craft x` with `can_craft(x)`. Assert that `known` equals all node ids.
  - `crafting_is_gated`:
    - a start cannot craft `tool:pickaxe` but can craft `flask`;
    - legacy can craft every recipe id;
    - after learning `iron_smelting`, it can craft `tool:pickaxe`.
  - `rows_show_known_noted_and_frontier_only`:
    - for a start, no row is `iron_smelting` (not learnable, no note);
    - `woodworking` is `Frontier` unless it is known;
    - after one `Dig "wood"`, `woodworking` is `Noted { xp: 1, of: 6 }`, unless it is known.
- [ ] **Step 2: Run, expect a FAIL.** `cargo test -p universe-procgen knowledge`: `Mind` and `rows` are missing.
- [ ] **Step 3: Implement** `Mind`, `act`, `starting` and `rows` as described in the Rules above.
- [ ] **Step 4: Run, expect a PASS.** `cargo test -p universe-procgen knowledge`.
- [ ] **Step 5: Commit.** `feat(knowledge): amnesiac starts, learning by doing, recipe gating`

### Task 3: Crash site, saves and session

**Files:**
- Create: `crates/universe-procgen/src/crash.rs` (and `pub mod crash;` in `lib.rs`)
- Create: `crates/universe-client/src/knowledge.rs` (the plugin, resources, and the save glue)
- Modify: `crates/universe-client/src/save.rs` (`WorldState`), `session.rs` (`begin`, `restore`, `Saver::state`), `player.rs` (`spawn`), `main.rs` (register the plugin), `menu.rs` tests (`state()` helper fields)

**Interfaces:**
- Consumes: `Graph::embedded`, `Mind` from Task 2.
- Produces:
  ```rust
  // procgen crash.rs
  pub fn crash_site(world: &crate::city::World, seed: Seed) -> (i32, i32);
  // client knowledge.rs
  #[derive(Resource, Clone, Debug, Default, PartialEq)] pub struct Memory(pub Mind); // Default = legacy
  #[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "lowercase")] pub enum Helmet { #[default] Intact, Cracked }
  #[derive(Resource, Debug)] pub struct CrashStart; // present only while a brand-new world's player has not spawned
  pub struct KnowledgePlugin;
  // save.rs WorldState gains:
  #[serde(default)] pub knowledge: Option<Mind>,   // None = legacy
  #[serde(default)] pub helmet: Helmet,
  ```

**`crash_site`.**
- Use `rng = seed.derive("crash").rng()`.
- Try up to 64 candidates at angle `rng.next_f32() * TAU` and radius `rng.range_f32(150.0, 600.0)`, rounded to `i32`.
- Accept the first candidate with `!world.in_city(x, z)` where the voxel at `surface_at(x, z)` is not water (compare with the water voxel constant in `voxel.rs`).
- Fall back to `world.street_near(0, 0, 2048).unwrap_or((0, 0))`.

**`begin`.**
- **Fresh world** (the `None` arm): insert `Memory(Mind::starting(Graph::embedded(), Seed(seed)))`, `Helmet::Cracked` and `CrashStart`.
- **Load error:** insert `Memory::default()` (legacy) and `Helmet::Intact`.
- **Loaded save:** the resources are set by `restore` from `Pending`:
  - `knowledge: None` gives `Mind::legacy()`;
  - otherwise the saved mind;
  - the helmet comes from the save.

**`player::spawn`.** When `CrashStart` exists and there is no `SpawnAt`, use `crash_site(w, Seed(world seed))` and remove `CrashStart`.

**`Saver::state`.**
- `knowledge: (!memory.0.legacy).then(|| memory.0.clone())`;
- `helmet: *helmet`.

- [ ] **Step 1: Write the failing tests:**
  - procgen `crash_site_is_wild_and_deterministic`: for seeds 0..16, the same result twice, `!in_city`, and a distance from the origin of at least 100.
  - client `save.rs` `old_saves_are_legacy`: a TOML string of a pre-stage-1 save (copy the shape of an existing save test without the new fields) deserialises with `knowledge == None` and `helmet == Helmet::Intact`.
  - client `save.rs` `minds_round_trip`: a `WorldState` with `Some(Mind::starting(..))` and `Helmet::Cracked` survives `save` then `load` in a temp dir.
  - client `ships.rs` or `save.rs` `arrivals_keep_their_mind`: the state produced by the existing arrival helper (`ships.rs` `arrive`) keeps `knowledge` and `helmet` from the departing state.
- [ ] **Step 2: Run, expect a FAIL.** `cargo test -p universe-procgen crash && cargo test -p universe-client save ships`: compile errors.
- [ ] **Step 3: Implement** everything listed under Interfaces and the wiring rules above. `KnowledgePlugin::build` does `init_resource::<Memory>()` and `init_resource::<Helmet>()`.
- [ ] **Step 4: Run, expect a PASS.** Same commands, then `cargo test --workspace`.
- [ ] **Step 5: Commit.** `feat(survival): amnesiac crash start; minds and helmets are saved, old worlds stay legacy`

### Task 4: Learning hooks, gated crafting, knowledge pane

**Files:**
- Modify: `crates/universe-client/src/interact.rs` (dig completion), `crafting.rs` (gating, pane, learning on craft), `knowledge.rs` (`learn` helper and news)

**Interfaces:**
- Consumes: `Memory` and `Helmet` from Task 3; `Mind::act`, `can_craft`, `rows` and `RowState` from Task 2; `crate::dialogue::News::post`.
- Produces:
  ```rust
  // client knowledge.rs
  pub fn learn(memory: &mut Memory, news: &mut News, kind: ActionKind, what: &str); // posts "Remembered: <title>" per learnt id
  // client crafting.rs (pure, tested)
  fn visible(all: &[Recipe], mind: &Mind) -> Vec<usize>;   // indices into all, in order, that mind.can_craft
  fn clamp(cursor: usize, len: usize) -> usize;            // 0 when len == 0
  enum Pane { Crafting, Knowledge }                        // field `pane` on CraftingOpen, default Crafting
  ```

**Hooks:**
- **Dig.** In `mine_and_place`, when a dig completes with a material (`material(voxel)`), call `learn(.., ActionKind::Dig, m.name)`. Add `Memory` and `News` to an existing tuple param to stay under Bevy's parameter limit.
- **Craft.** In `crafting::keys`, a successful `Enter` calls `learn(.., ActionKind::Craft, &recipe.output.id())`.

**The crafting pane:**
- It lists only `visible` recipes.
- `j`/`k` move within them.
- `Enter` crafts `all[visible[cursor]]`, and does nothing on an empty list.

**`n` toggles the pane.**

**The knowledge pane:**
- It shows `rows(graph, mind)` grouped under domain headers:
  - `Known`: `■ <title>`;
  - `Noted`: `▪ <title>  <xp>/<of>`;
  - `Frontier`: `□ <title>`.
- `j`/`k` move the cursor, and `Enter` shows the selected node's `summary` in the existing message line.
- The help line gains `n knowledge`.

- [ ] **Step 1: Write the failing tests** in `crafting.rs` tests:
  - `starts_see_only_known_recipes`: `visible(&recipes(), &Mind::starting(g, Seed(1)))` contains the index of `flask` and not the index of `tool:pickaxe`. With `Mind::legacy()`, its length is `recipes().len()`.
  - `cursor_is_clamped_to_visible`: `clamp(5, 3) == 2` and `clamp(4, 0) == 0`.
- [ ] **Step 2: Run, expect a FAIL.** `cargo test -p universe-client crafting`.
- [ ] **Step 3: Implement** `visible`, `clamp`, the panes, the hooks and `learn`.
- [ ] **Step 4: Run, expect a PASS.** `cargo test -p universe-client`, then clippy on the workspace.
- [ ] **Step 5: Commit.** `feat(survival): learn by digging and crafting; crafting gated by knowledge; knowledge pane`

### Task 5: Cracked helmet HUD, opening line, docs, live check

**Files:**
- Modify: `crates/universe-client/src/hud.rs` (compass and status line visibility), `knowledge.rs` (opening line), `README.md` (one bullet)

**Interfaces:**
- Consumes: `Helmet`, `CrashStart` and `Memory` from Task 3.
- Produces:
  ```rust
  // client knowledge.rs (pure, tested)
  pub fn opening_line(graph: &Graph, mind: &Mind) -> String;
  ```

**`opening_line`** returns exactly `"My helmet is cracked. I remember fire, shelter, clean water... and <A> and <B>. Nothing else."`:
- `<A>`, `<B>`, … are the titles of the non-survival known nodes in `rows` order, joined with `", "`, and with `" and "` before the last one.
- It is posted to `News` once, when the `CrashStart` spawn happens. Run it in the same system that removes `CrashStart`, or in a system ordered before it.

**HUD.** With `Helmet::Cracked`, the compass node and the status line get `Visibility::Hidden`. With `Intact`, they are shown. Use a change-detected system (`Res<Helmet>` `is_changed`, plus the first run), not a per-frame write.

**README.** Under the gameplay bullets: "You start as an amnesiac survivor: recipes unlock as you recover real science by digging and crafting (Tab, `n`)."

- [ ] **Step 1: Write the failing test** `opening_line_names_the_seeded_memories`: for a mind knowing the survival nodes plus `woodworking` and `ore_recognition`, the line contains both titles, joined by `" and "`, and ends with `"Nothing else."`.
- [ ] **Step 2: Run, expect a FAIL.** `cargo test -p universe-client knowledge`.
- [ ] **Step 3: Implement** the line, the news post and the HUD visibility system, and add the README bullet.
- [ ] **Step 4: Run all the gates** listed in Global Constraints.
  - Expected: all clean, with the test count above 244.
- [ ] **Step 5: Run a live check** (release build; use test world names, never the user's worlds `prova` and `world-1`). Run `universe --world kc-test --third-person --screenshot-after 8 --exit-after 10`:
  - the screenshot shows open ground, not a lit street;
  - there is no compass;
  - the opening line is visible.

  Then run `universe --world prova`-style legacy loading against a **copy** of an old save under a new test name. The full HUD and every recipe should be there. Delete the test worlds afterwards.
- [ ] **Step 6: Commit.** `feat(survival): cracked helmet HUD and the opening memory`
