# The survival loop: crash, amnesia, knowledge, a modular HUD, a ship to repair

Status: draft for review. Date: 2026-12-09.

## Intent

Today a new world drops the player into an intact, lit city. Every recipe is known from the start, and ships are bought with credits. The player has no reason to explore and is never told what to do next ("non capisco cosa fare e come migliorare").

This design gives the game a spine:

- **The crash.** The survivor crash-lands on a world after an apocalypse and wakes beside the wreck of their own ship. They remember almost nothing.
- **Recovering knowledge.** To survive, and in the end to leave, they recover *knowledge*. It is a map of real science: chemistry, metallurgy, electronics, energy, astronautics. It comes back three ways:
  - artefacts found in ruins and wrecks;
  - experience from doing things;
  - fragments of memory that return at key discoveries and tell the story of the accident.
- **The HUD is equipment.** At first the cracked helmet shows almost nothing. Crafted helmets, a wrist computer and the ship's repaired on-board computer each add HUD modules: compass, scanner, map, inventory grid with the character, knowledge map, memories.
- **The ship is repaired, never bought.** Each component needs knowledge, materials and a station. A full repair lets the survivor fly with the existing spaceflight physics.

Every world draws one of three **scenarios** from its seed:

- **A. Alone.** Animals, ruins and traces only.
- **B. Survivors.** A few factions hold fortified outposts and trade by barter.
- **C. Natives.** Peoples of the planet who were spared, and to whom the survivor is a stranger.

The user wants:

- realism: real science and nothing magic;
- modularity: knowledge, artefacts and HUD modules can be added without code;
- a game that tells the player what to do by what they are missing, not by quest markers.

## Goals

1. New worlds start at a crash site with an amnesiac survivor and a damaged helmet.
2. A **knowledge map** stored as data (`assets/knowledge/*.toml`):
   - the science is fixed and true;
   - it gates recipes, HUD modules and ship repairs.
3. **Seed-driven variation** inside that fixed science:
   - starting memories;
   - which artefacts exist where;
   - the resource-dependent paths;
   - ship damage;
   - memory fragments;
   - the scenario.
4. **Artefacts** in ruins and in the wreck. Studying an artefact teaches knowledge.
5. **Learning by doing**, for small steps, so a player is never stuck.
6. **Memories:** fragments of the accident that unlock at key nodes, with a log, giving the story and the next goal.
7. A **modular HUD**. Modules come from equipped hardware (helmet tiers, wrist computer, ship computer). The hardware is crafted, and crafting it needs knowledge.
8. **Ship repair** by component, ending in a launch using `ships.rs` and `astro.rs`.
9. **Scenario A/B/C per seed.** Factions, dialogue and trade are active only in B and C.
10. Old saves keep working.

## Non-goals (later designs)

- Realistic ruins, wreck and building geometry from the Blender modular kit. This design uses simple voxel placeholders.
- Farm, home and storage.
- Fauna AI.
- Solar-system sky rendering.
- Graphics.

## Anti-goals

These count as failure even if the design technically works:

- **Fake science.** No "tech points" and no invented elements. Every node states a true principle in one or two sentences, and its recipes match real bills of materials, as `craft.rs` already does.
- **A grind.** Experience bars that need hundreds of repetitions. Learning by doing gives small, quick steps; the big jumps come from exploring.
- **A soft-lock.** In any world, seed or scenario, the ship must be repairable. A test enforces this.
- **HUD clutter.** The HUD stays minimal. The only modules shown are the ones the player built.
- **Breaking existing worlds.**
- **A slower low preset on the T480.** The HUD redraws only on change, and the knowledge data costs nothing per frame.

## Constraints

- Rust and Bevy 0.20.1. Peers agree on the world from the seed alone.
  - Artefact placement and ship damage are pure functions of the seed. They must never use the thread RNG, wall time or float hashing.
- Knowledge data is embedded in the binary (`include_str!`). Mods can override it with a directory at runtime later; that is not in this design.
- Saves are TOML (`save.rs` `WorldState`). New fields use `#[serde(default)]`.
- The UI is Bevy UI, as `hud.rs` and `crafting.rs` already use. vim-style keys (`j`/`k`, `h`/`l`, `Enter`, `x`) are kept.

## Approaches considered

- **A. Data files for the knowledge map.** Fixed real science, modular and moddable, but it needs a loader and validation.
- **B. Hard-coded in Rust.** Simplest and checked by the compiler, but every addition means recompiling. Rejected: not modular.
- **C. Knowledge graph generated from the seed.** Varied, but random nodes cannot stay true to real science. Rejected as the source of the science.

**Chosen (the user's call): a mix of A and C.** The science graph is fixed data, as in A. The seed decides the player's *path* through it, as in C (see "Seed variation").

## Design

### 1. The knowledge map (data)

Each file in `assets/knowledge/` holds nodes for one **domain**:

- `survival`
- `chemistry`
- `metallurgy`
- `materials`
- `electronics`
- `energy`
- `computing`
- `optics`
- `astronautics`
- `biology`

A node:

```toml
[[node]]
id = "iron_smelting"
domain = "metallurgy"
title = "Smelting iron"
# One or two true sentences; shown in the knowledge screen.
summary = "Carbon monoxide from burning charcoal reduces iron oxide to metallic iron above ~1200 °C; a bloomery yields spongy iron to forge."
requires = ["fire", "ore_recognition"]   # all of these
requires_any = []                       # at least one of these, if non-empty
unlocks = { recipes = ["tool:pickaxe", "block:furnace"], hud = [], repairs = [] }
# Learning by doing: actions that add experience to this node, and how much it needs.
learn_by = [{ action = "dig", what = "basalt", xp = 1 }, { action = "craft", what = "block:workbench", xp = 3 }]
xp = 10        # 0 = cannot be learnt by doing (artefacts only)
memory = ""    # id of a memory fragment this node unlocks, if any
```

Rules:

- **Identifiers.** Recipes are identified by `Item::id()` strings (`tool:pickaxe`, `block:19`). HUD modules and ship repairs are identified by their own ids (sections 5 and 6).
- **Gating.** A recipe can be crafted only if at least one known node unlocks it. A recipe that no node unlocks is a data error, caught by a test.
- **Learning a node.** A node is learnt when all of `requires` are known, and at least one of `requires_any` when that list is non-empty, and one of these happens:
  - its `xp` is reached;
  - an artefact that teaches it is studied (section 3);
  - it is a starting memory (section 2).
- **Locked progress is kept.** Experience and artefacts gathered for a node whose prerequisites are missing are kept as *notes*. The node completes as soon as its prerequisites do.
- **Size.** About 50 nodes in the first data set, enough to reach a full ship repair. The exact list is left to the builder, within the rules above. Sources are real-world processes: bloomery iron, the Hall-Héroult process for aluminium (needs electricity), silicon purification, p-n junctions, electrolysis, nuclear thermal rockets.

**Validation** (Rust tests over the embedded data):

1. Ids are unique.
2. Every reference resolves.
3. `requires` and `requires_any` form no cycle.
4. Every recipe in `craft::recipes()` is unlocked by at least one node.
5. Every HUD module and repair is unlocked by at least one node.
6. **Reachability.** For a sample of seeds, multiplied by the 3 scenarios, a simulated player reaches "ship repaired". The player starts from the seed's starting memories, can do every `learn_by` action whose material exists on that planet, and can study every artefact placed in that world's sample region.

### 2. Seed variation (what C contributes)

All of these are pure functions of `(world seed, stage name)`, in the same style as `rand.stream` in the forge.

- **Starting memories.** All `survival` tier-0 nodes (fire, water purification, shelter), plus 2 or 3 nodes drawn from tier 1 of other domains. One survivor may remember chemistry, another electronics.
- **Resource paths.**
  - Nodes with `requires_any` offer alternatives, for example "structural metal" through iron or through aluminium.
  - The planet's composition (`matter` yields of its common voxels) decides which alternative is cheap.
  - Artefact placement leans toward the expensive alternative, so the knowledge to get around it is findable.
- **Artefacts.** Which artefacts each ruin holds (section 3).
- **Ship damage.** Which components are broken, and how badly (section 6). Never all of them, and never none.
- **Memory fragments.** Each fragment's text is a template with seeded slots: the ship's name, the crew, what went wrong. The order of fragments follows the knowledge path.
- **Scenario A/B/C.** Drawn from the seed with weights A 35 %, B 40 %, C 25 % (the builder may tune them). Stored in the save, so a world never changes scenario.

### 3. Artefacts

These are world objects placed deterministically, per chunk, from the seed. They appear:

- inside city ruins (the existing `city.rs` districts);
- inside the ship wreck;
- in a few scattered sites (camps, crash debris).

| Kind | How it teaches | Needs |
|------|----------------|-------|
| Book / manual | read in the knowledge screen; study time 5-20 s | nothing |
| Data drive | read on the wrist computer | wrist computer |
| Device (pump, motor, circuit board…) | dismantle at a workbench: teaches, and yields its materials | workbench |
| Terminal | fixed in place; read on site | wrist computer, and energy |
| Wreck log | in the wreck; tells memories and points to the first goals | nothing |

- **Knowledge is not matter.** Studying an artefact never consumes it for other players. Books and terminals stay in the world, so in multiplayer every player can learn from the same library and nothing can be griefed. Dismantled devices are the exception: they are consumed, and they are a normal world edit, synced like any other.
- **Representation.**
  - Artefacts are entities with a small placeholder mesh and an interaction prompt (`E`).
  - Their identity is `(chunk, index)`, so all peers see the same set.
  - Taken devices are recorded in the edit log.
- **Ruins.** Cities become ruins in a minimal way in this design: most windows dark, neon rare, some floors missing. Proper ruined geometry comes with the Blender kit.

### 4. Memories

- A memory fragment is a short text in the first person: what the survivor recalls of the accident, the crew and the mission.
- Fragments unlock at specific nodes (`memory = "…"`).
- The **memories log** is a HUD module: the wrist computer shows it, and the cracked helmet shows only the newest line.
- Each fragment ends on what to do next, in the story's own terms. For example: "The reactor scram held. If I can rebuild the coolant loop…" points at the repair that needs `heat_exchange`.
- This is the game's only guidance. There are no quest markers.

### 5. The modular HUD

The HUD is assembled from **modules**. Each one is a separate Bevy plugin behind an `HudModule` id, and it shows only when equipped hardware provides it.

| Hardware | Slot | Provides | Unlocked by (example) |
|----------|------|----------|-----------------------|
| Cracked helmet (start) | helmet | crosshair, vitals (no numbers), newest memory line, hand crafting list | start |
| Helmet Mk1 | helmet | + compass, status line, hotbar labels | `optics_basic` + `electronics_basic` |
| Helmet Mk2 | helmet | + scanner: composition of the looked-at block, creature info | `spectroscopy` |
| Wrist computer | wrist | inventory grid with a live 3D preview of the survivor, knowledge map, memories log, data drives, terminals | `computing_basic` |
| Ship computer (repaired) | ship | regional map, system map, ship status, launch planning | `avionics` repair |

- **Slots.** Equipment has slots for helmet, suit and wrist. The suit tier changes cargo capacity and vitals, not the HUD.
- **Crafting.** The hardware is crafted like any item, and its recipe is gated by knowledge.
- **The main screen.** `Tab` opens the terminal screen. Its tabs (Inventory, Crafting, Knowledge, Memories, Map) are exactly the modules available.
  - With only the cracked helmet, it shows the text cargo and hand-crafting list of today's screen.
  - The wrist computer replaces that with a grid and the survivor preview. The survivor is rendered to a texture with the same rig and its idle clip.
- **The knowledge map screen.**
  - Nodes are laid out by domain, as columns, and tier, as rows.
  - Known nodes are lit, nodes with notes are dim with a progress bar, and unknown nodes show only their title once a neighbour is known.
  - `h`/`j`/`k`/`l` move and `Enter` shows the summary.
- **Cost.** Modules update only when their data changes (Bevy change detection). They add no per-frame work on low.

### 6. The wreck and its repair

- **The site.** The crash site is a seeded spot a short walk from the spawn, chosen near ruins. The wreck is a voxel placeholder structure until the Blender kit replaces it.
- **Components.** It has six: hull, reactor, nozzle, propellant tank, avionics, life support. Each one is in one of three states:
  - `ok`
  - `damaged`: repair it with materials and knowledge;
  - `destroyed`: it must be rebuilt, which needs a station and more knowledge.
- **Repairs.** Each repair has an id (`repair:reactor`), a bill of materials, a station, and the knowledge node that unlocks it.
- **What repairs give.**
  - Repairing the avionics enables the ship computer's HUD modules.
  - A full repair makes the wreck an `OwnedShip` for the existing launch flow (`ships.rs`): hydrogen from electrolysis, Δv and propellant from `astro.rs`.
- **No more buying ships** in new worlds. The dialogue option to buy a shuttle is removed for them. Old worlds keep it.

### 6b. Multiplayer and the universe: where each survivor crashes

These are the user's calls: survivors crash apart, so nobody meets a hostile player while weak, and **the universe is unbounded**. The universe is not a fixed set of planets. It is an endless lattice of star systems derived from a single universe seed plus coordinates. Every peer derives the same systems, and the p2p network shares only edits and discoveries.

- **Identity.** Each survivor has a stable **survivor id**:
  - the libp2p peer id when online;
  - a seeded id stored in the save when offline.
- **Crash site.** A new survivor crashes at `f(universe seed, survivor id)`: a system and planet of their own, usually far from other players'. Players meet once they repair a ship and fly.
- **Crashing with friends.** Joining a friend explicitly (an invite, or `--peer` with "crash with them") puts you on **their planet**, with your own wreck at least 1 km from theirs.
- **What is per survivor.** Knowledge, memories, equipment and the repair state of the wreck. They live in the survivor's local save. The protocol needs no new messages for this design.
- **Not in this design.** The unbounded universe itself (coordinates, system streaming, p2p topics per system), piloting ships through space with seamless landings in the style of No Man's Sky, and realistic object geometry. Each gets its own design: "universe and spaceflight", and the "Blender modular kit". Until then:
  - stage 1 crashes the survivor on the world being created;
  - stage 4 launches through today's `ships.rs` trip flow, which the spaceflight design will replace.
- **PvP.** The game has no player-versus-player damage. This design adds none.

### 7. Scenarios

| | A. Alone | B. Survivors | C. Natives |
|-|----------|--------------|------------|
| Factions and dialogue | off | on: outposts, barter (credits shown as barter value) | on: languages to decipher, trust earned slowly |
| Artefacts | more and richer | normal; some held by factions (trade, jobs) | fewer in ruins; natives teach some nodes through dialogue |
| Threats | environment, animals | raiders (hostile factions) | taboos: actions that anger natives |

- The existing `society`, `language` and `dialogue` systems are reused. The scenario only switches them on or off and tunes them.
- Other players in p2p appear in every scenario, as other survivors.

### 8. Saves and old worlds

New `WorldState` fields, all `#[serde(default)]`:

- `scenario`
- `knowledge`: known ids, notes `{id: xp}`, studied artefacts
- `memories`
- `equipment`
- `wreck`: component states

A world saved before this design has no `knowledge` field. It loads as **legacy**:

- every node is known;
- the HUD has every module;
- it has no wreck and no scenario switches;
- ship buying works as before.

### 9. Delivery in stages

Each stage is playable on its own and gets its own plan. Recommended order:

1. **Knowledge core.**
   - data format, embedded loader and validation tests;
   - learning by doing;
   - starting memories;
   - recipe gating;
   - a text knowledge screen;
   - crash-site start with the cracked helmet;
   - legacy worlds.
2. **Artefacts and memories.**
   - placement in ruins and wreck;
   - study and dismantle;
   - memory fragments and log;
   - minimal ruin dimming.
3. **Modular HUD.**
   - module plugins;
   - equipment slots;
   - helmet Mk1 and Mk2;
   - wrist computer with the inventory grid and survivor preview, and the graphical knowledge map.
4. **Wreck repair.** Components, repairs, the ship computer modules, and the launch.
5. **Scenarios A/B/C.**

### 10. Acceptance (whole design)

- A new world on any seed:
  - starts at a wreck;
  - the newest memory line suggests a first goal;
  - and, from the validation tests, the ship is repairable.
- No recipe can be crafted without its knowledge.
- A player who never finds an artefact can still learn the tier-0 and tier-1 nodes by doing.
- An old save loads as legacy with nothing lost.
- The low preset on the T480 stays within 5 % of the current frame time with the HUD fully equipped.
- All knowledge summaries are true. The builder cites a source for each in a comment, such as a textbook or an encyclopaedia entry, for review.

## Decisions settled after the builder check

These are the author's calls, marked so the user can check them.

- **Other planets.**
  - A world reached by ship gets its own scenario, artefacts and ruins, but no wreck: you arrive in your ship.
  - Knowledge, memories and equipment travel with you, because they are in the survivor's head and kit.
  - A planet first reached from a legacy world is legacy too.
- **Old worlds keep intact cities.**
  - World generation gains a `generation` input in its seed contract: 1 is today's intact cities, 2 is ruins. Saves without the field are 1.
  - The p2p world topic includes it, so peers on different generations never share a world.
- **Terminal energy** is the suit's EN vital: reading drains it. There is no power grid in this design.
- **Artefacts are voxels.**
  - Books, data drives, devices, terminals and wreck logs are new voxel types, placed by world generation.
  - Studying reads them. Dismantling a device sets it to air, which is an ordinary edit, so the edits format (`UVED` v1) and the wire protocol stay unchanged.
  - Which node an artefact teaches is a pure function of `(seed, cell)`.
- **Survivor preview.** It renders to a texture only while the inventory screen is open, at 256x256 on low and 512x512 above. The frame-time budget applies to play, not to open menus.

## Left to the builder

- The exact node list and its texts, within the rules and anti-goals.
- Artefact density and study times.
- Fragment templates.
- Placeholder meshes.
- The weights of the scenario draw.
- The HUD layout details, in the existing UI style.
