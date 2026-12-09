# The survivor: a Blender-built, skinned, animated protagonist

Status: design, awaiting approval. Date: 2026-12-09.

## Intent

Every player is the same character: an alien who survived an apocalypse on
their own planet. To survive they must recover lost knowledge, use
technology, evolve, and build a home, storage, weapons, a farm and a ship.
This design covers the first step: the character itself and its
animations. The quality bar is "top-tier realistic game", built by Blender
running headless from parametric, deterministic scripts, and modular so
that later characters and creatures reuse the same parts.

Why now: animation quality is the user's priority. Today's characters are
rigid boxes that rotate at their joints, with no skeleton and no skin.
That cannot reach the bar, so the character pipeline is replaced, not
patched.

## Goals

1. **Pipeline.** A Blender build pipeline (`tools/blender/forge/`) runs as
   `blender -b --factory-startup -P`. From a spec file and a seed it
   produces a skinned mesh, a skeleton, LODs, materials and an animation
   library, exported as one `.glb`.
2. **Determinism.** The same spec, seed and Blender version produce the same
   bytes. A check builds twice and compares content ids (the FNV-1a ids
   from `procgen::gltf`).
3. **Modularity.** These parts are independent modules with small
   interfaces:
   - skeleton standard
   - body generator
   - materials
   - one module per animation
   - LOD reduction
   - export

   A new character is a new spec file, not new code. A new motion is one
   module.
4. **The survivor.** A slender alien, about 1.9 m, digitigrade legs, a
   short tail, two head crests, and a scavenged suit (plates, straps, a
   pack).
5. **Animation set.** Every clip is authored procedurally in Blender from
   parameters, with no hand keys:

   | Group | Clips |
   |-------|-------|
   | Locomotion | idle (breathing, weight shifts), walk, run, sprint, crouch-walk |
   | Air and landing | jump start, fall loop, land (soft and hard) |
   | Parkour | climb loop, mantle, slide, vault |
   | Combat | aim rifle, fire recoil, melee strike, hit (front and back), die |
   | Work | interact or pick up, dig or mine loop, craft at a bench |

   Locomotion clips loop seamlessly. Each walk and run cycle covers a
   distance the game can match exactly, so feet do not slide.
6. **In game.**
   - **Loading:** the `.glb` is embedded in the binary and loaded with
     `bevy_gltf`; `bevy_animation` plays it.
   - **Locomotion:** a graph blends idle, walk, run and sprint by speed.
   - **One-shots:** jump, land, mantle, slide, hit and others cross-fade
     in and out of locomotion.
   - **Procedural layers:**
     - foot IK on uneven voxel or smooth ground;
     - head and spine aim with the camera pitch;
     - lean into turns.
   - **Used by:** third person, the inventory character preview, remote
     players, and first-person arms and legs (the body is visible when
     looking down).
7. **Low end.** The same skeleton and clips run on every preset; only the
   mesh changes. The meshes have these budgets:

   | LOD | Triangles | Used on |
   |-----|-----------|---------|
   | LOD0 | ≤ 12k | high and ultra |
   | LOD1 | ≤ 3k | medium, and far away on high |
   | LOD2 | ≤ 800 | low, and very far |

   The skeleton has at most 48 bones, so skinning stays cheap on a UHD 620.
   On low, the pixel canvas makes it read as pixel art.
8. **p2p.** Unchanged wire format. Everyone has the same model, so peers
   derive locomotion from motion, as remote avatars do today.
9. **Blender round trip.** The add-on gains "Build survivor", which runs
   the same pipeline in your Blender session so you can inspect or tweak
   the result. The spec file stays the source of truth.

## Non-goals (later designs, in this order)

1. A sci-fi inventory screen with the character preview. It depends on
   this design.
2. Base building: home, storage and farm.
3. Knowledge and evolution progression, and the apocalypse story.
4. Ship building.
5. Moving alien NPC species onto the same pipeline. They share the
   skeleton standard, but each gets its own spec later.
6. Shadow and graphics-efficiency work beyond what the character needs.

## Anti-goals

- No Blender at game build time. `cargo build` and the Nix package must not
  need it. Generated `.glb` files are committed, and Blender only
  regenerates them.
- No pay or skins. The protagonist is the same for everyone.
- Nothing nondeterministic in the scripts: no time, no unseeded RNG, and no
  dependency on dict or set order that differs between runs.
- No sliding feet, no T-pose flashes on clip changes, and no frame drops
  on low.

## Constraints

- **Blender:** pinned by the flake (nixpkgs `blender`, 5.2.3 today). The
  `.glb` records the Blender and pipeline versions. Determinism is promised
  per Blender version, and a Blender upgrade is a deliberate regeneration
  commit.
- **Size:** the binary stays compact. The survivor `.glb` (three LODs, about
  25 clips) must be ≤ 1.5 MB. Textures are avoided where vertex colour and
  material parameters suffice; if any are needed, they are small.
- **Bevy 0.20.1:** turn on the `bevy_gltf` and `bevy_animation` features.
  `cargo deny` must still pass.
- **Licences:** everything is generated by our scripts, with no third-party
  meshes or mocap, so the assets are MIT/Apache like the code.
- **Workflow:** the repository's TDD, typos, clippy and fmt rules apply to
  Rust. The Python scripts get their own checks, run headless in Blender
  (below).

## Approaches considered

- **A. Blender builds it from scripts (chosen by the user).** Full Blender
  power: skin and remesh modifiers, automatic weights, shape keys, the glTF
  exporter. The output can be edited by hand. The cost is a Blender step to
  regenerate assets.
- **B. Keep everything in Rust and add a skeleton.** No Blender dependency,
  but reaching realistic skinning, weights and motion means re-implementing
  what Blender already does. Rejected.

## Design

### Pipeline layout (`tools/blender/forge/`)

| File | What it does |
|------|--------------|
| `build.py` | Entry point: `blender -b --factory-startup --python-exit-code 1 -P build.py -- --spec <toml> --out <glb>`. Clears the scene and runs the stages. |
| `spec.py` | Reads the TOML spec into frozen dataclasses: proportions, seed, palette, LOD budgets, list of clips with parameters. |
| `rand.py` | The only source of randomness: a seeded `random.Random` per stage name, so stages do not shift each other's streams. |
| `skeleton.py` | **The skeleton standard**: fixed bone names and hierarchy (`root`, `pelvis`, `spine_01..03`, `neck`, `head`, `crest_l/r`, `clavicle_l/r`, `upperarm`, `forearm`, `hand`, `finger_a/b`, `thigh`, `shin`, `ankle`, `foot`, `toe`, `tail_01..04`), placed from spec proportions. The rest of the pipeline and the game rely on these names. |
| `body.py` | Body mesh from a skin-modifier lattice over the skeleton, then subdivision and remesh, crests and tail. Suit pieces are separate objects joined at the end. Automatic weights, then weight cleanup (≤ 4 influences per vertex, normalised). |
| `materials.py` | Principled BSDF materials from the palette: skin, suit fabric, metal plates and emissive accents. |
| `lod.py` | Decimates to the LOD budgets, keeping the same skeleton and weights. |
| `motion/` | One module per clip family (`locomotion.py`, `air.py`, `parkour.py`, `combat.py`, `work.py`). Each exposes `build(rig, params) -> Action`. They share `motion/kit.py` helpers: phase curves, two-bone IK for feet and hands, overlap and follow-through for tail, crests and spine, and key reduction. |
| `export.py` | Fixed glTF exporter settings: animations as actions, skinning, no cameras or lights, sorted names, and the extras block that records versions. |
| `checks.py` | Run after the build, and on its own via `--check <glb>`. Verifies: bone names match the standard, every clip in the spec exists, loops close (first and last pose equal within tolerance), triangle and bone budgets, feet stay planted during stance (foot speed near 0), and file size. |

The spec lives at `assets/specs/survivor.toml`. The output is
`assets/models/survivor.glb`, committed, plus a `.contentid` beside it.

### Determinism

- Blender starts with `--factory-startup` and the scene is cleared.
- All randomness goes through `rand.py`.
- Objects and actions are created in spec order.
- The exporter runs with fixed options.
- `tools/blender/forge/verify.sh` builds twice into temporary files and
  compares content ids. CI runs it only on a job that has Blender, as an
  optional job.

### Game integration (`universe-client`)

- **`character.rs` (new):**
  - Embeds `survivor.glb` and spawns the scene.
  - Builds the `AnimationGraph`:
    - a locomotion blend by ground speed (idle, walk, run, sprint);
    - one-shot nodes for actions, cross-faded with `AnimationTransitions`.
  - Maps game state to clips: `Player` fields such as mantle, slide,
    climbing, sprinting and grounded, plus combat and work events.
- **`ik.rs` (new):**
  - After animation, adjusts hips and ankles so feet rest on the ground
    under them: a raycast against voxels, two-bone IK.
  - Rotates spine and head toward the aim pitch.
  - Everything is deterministic and frame-rate independent.
- **LOD:** picked from the quality preset and distance.
- **`avatar.rs`:** uses the new character, and so do remote players in
  `peers.rs`. The `skin` setting and `player_skin` usage go. Alien NPCs
  keep the old rigid models until their own design.
- **Tests (Rust):**
  - the embedded `.glb` parses;
  - it has every bone of the standard and every clip;
  - the speed-to-blend weights mapping;
  - clip selection from player state;
  - the IK solver (reach, unreachable target, bend direction);
  - foot-plant error on a step.

## Testing

- **Python checks in `checks.py`**, run headless. A failing check makes
  Blender exit non-zero.
- **Rust unit tests** for the mapping, blending and IK. These are pure
  functions, tested first (TDD).
- **Determinism check**: build twice and compare content ids.
- **Live checks**: screenshots in first and third person of walk, run,
  jump, mantle, slide and aim on each preset, plus a benchmark comparing
  low against the current build.

## Left to the builder

- Exact proportions, palette and curve shapes within the stated look.
- Key-reduction tolerances.
- How the locomotion blend is laid out in the graph.
- Whether first-person uses the full body or a separate arms-only mesh.
  Prefer the full body with the head bones hidden.
