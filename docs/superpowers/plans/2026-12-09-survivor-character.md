# Survivor Character Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the rigid box characters with one Blender-built, skinned,
animated survivor alien, driven in game by blended skeletal animation,
foot IK and aim.

**Architecture:**
- A modular Python pipeline (`tools/blender/forge/`) runs headless in
  Blender. It turns `assets/specs/survivor.toml` plus a seed into
  `assets/models/survivor.glb`, which is committed. Pipeline checks run
  inside Blender.
- The game embeds the `.glb` and loads it with `bevy_gltf`.
- A locomotion blend and one-shot clips play through `bevy_animation`.
- Pure Rust modules hold the decisions: clip selection, blend weights and
  IK. Thin Bevy systems apply them.

**Tech Stack:**
- Blender 5.2.3 (Python 3.13, `tomllib`), headless with `-b --factory-startup`
- Rust 1.97.1, Bevy 0.20.1 (`bevy_gltf`, `bevy_animation`)
- `serde_json` as a dev-dependency, for the glTF checks in tests

**Spec:** `docs/superpowers/specs/2026-12-09-survivor-character-design.md`

## Global Constraints

**Blender**
- Blender runs only to regenerate assets. `cargo build` and the Nix package
  never need it, and the `.glb` is committed.
- Invocation: `blender -b --factory-startup --python-exit-code 1 -P <script> -- <args>`.
  Use `nix shell nixpkgs#blender -c` or `nix develop .#art`.
- Determinism:
  - all randomness through `forge/rand.py` (seeded per stage name);
  - no time, no unseeded RNG;
  - objects and actions are created in spec order.

**Asset budgets**

| What | Limit |
|------|-------|
| LOD0 triangles | ≤ 12000 |
| LOD1 triangles | ≤ 3000 |
| LOD2 triangles | ≤ 800 |
| Bones | ≤ 48 |
| Bone influences per vertex | ≤ 4, normalised |
| `.glb` size | ≤ 1.5 MB |

**Content**
- Skeleton standard bone names, exactly: `root`, `pelvis`, `spine_01`,
  `spine_02`, `spine_03`, `neck`, `head`, `crest_l`, `crest_r`, and for
  each side `_l`/`_r`: `clavicle`, `upperarm`, `forearm`, `hand`,
  `finger_a`, `finger_b`, `thigh`, `shin`, `ankle`, `foot`, `toe`; then
  `tail_01`..`tail_04`.
- Clip names, exactly:
  - `idle`, `walk`, `run`, `sprint`, `crouch_walk`
  - `jump`, `fall`, `land_soft`, `land_hard`
  - `climb`, `mantle`, `slide`, `vault`
  - `aim_rifle`, `fire`, `melee`, `hit_front`, `hit_back`, `die`
  - `interact`, `dig`, `craft`
- Looping clips: `idle`, `walk`, `run`, `sprint`, `crouch_walk`, `fall`,
  `climb`, `dig`, `craft`, `aim_rifle`.
- Locomotion cycle distances are recorded in the glTF `extras`
  (`stride_m` per clip) so the game matches playback speed to ground speed.
- One protagonist for everyone. Remove the `skin` setting. NPC aliens keep
  `anim.rs` rigid models.
- Stays green on every commit: `cargo fmt --all --check`, `typos`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, and `cargo deny check` when dependencies change.

## Review Focus

1. **Clip changes in awkward states**, such as landing during a mantle, or
   a hit while sliding: no T-pose frame, no stuck one-shot. Pinned by
   `select_clip_priorities` and `one_shot_returns_to_locomotion` (Task 7).
2. **Speeds outside the table**: 0, negative, above sprint, NaN. Blend
   weights stay finite, non-negative and sum to 1. Pinned by
   `blend_weights_are_a_partition` (Task 7).
3. **Unreachable IK targets**, such as a foot over a ledge or a target
   beyond leg length: the leg straightens toward the target, with no NaN.
   Pinned by `ik_unreachable_straightens` (Task 8).
4. **A `.glb` missing a clip or bone**: the game logs it and falls back to
   `idle` or no IK, and never panics. Pinned by `missing_clip_falls_back`
   (Task 7) and by the embedded-asset test (Task 7).
5. **Many skinned avatars on low** (32 remote peers): they use LOD2 beyond
   20 m, and low-preset frame time does not regress more than 10 %.
   Pinned by `lod_for_distance` (Task 9) and the benchmark (Task 9).

---

### Task 1: Pipeline core, spec and skeleton standard

**Files:**
- Create:
  - `tools/blender/forge/__init__.py`
  - `tools/blender/forge/spec.py`
  - `tools/blender/forge/rand.py`
  - `tools/blender/forge/skeleton.py`
  - `tools/blender/forge/checks.py`
  - `tools/blender/forge/build.py`
- Create: `assets/specs/survivor.toml`
- Test:
  - `tools/blender/forge/tests/test_skeleton.py`
  - `tools/blender/forge/tests/run.sh`

**Interfaces:**
- Produces:
  - `spec.load(path) -> Spec`: a frozen dataclass with these fields:
    - `name: str`, `seed: int`, `height_m: float`
    - `proportions: dict[str, float]`
    - `palette: dict[str, tuple[float, float, float]]`
    - `lods: tuple[int, int, int]`
    - `clips: tuple[ClipSpec, ...]`, where `ClipSpec(name, family, loop, params: dict)`
  - `rand.stream(seed: int, stage: str) -> random.Random`
  - `skeleton.BONES: tuple[tuple[str, str | None], ...]`: (name, parent),
    in the order above
  - `skeleton.build(spec) -> bpy.types.Object` (an armature)
  - `checks.bones(armature) -> list[str]`, returning error strings
  - `build.py` stages run in a fixed order. Later tasks fill in the stage
    functions.
- `run.sh` runs every `tests/test_*.py` through Blender headless and exits
  non-zero on any failure. Each test file is a script that raises
  `AssertionError`.

- [ ] **Step 1: Write the failing test** `tests/test_skeleton.py`. It must
  assert:
  - all names in `BONES` are unique;
  - every parent appears earlier in `BONES`;
  - `len(BONES) <= 48`;
  - after `build(spec)`, the armature bone names equal `BONES` names, in
    any order;
  - `checks.bones(armature) == []`;
  - the head bone tail z is within ±3 % of `spec.height_m`;
  - feet are at z = 0 ± 0.01.
- [ ] **Step 2: Run it.** `nix shell nixpkgs#blender -c tools/blender/forge/tests/run.sh`.
  Expected: FAIL (ImportError).
- [ ] **Step 3: Implement** `spec.py`, `rand.py`, `skeleton.py`, `checks.bones`,
  `build.py` (CLI `--spec`, `--out`, `--check`), and `survivor.toml`:
  - height 1.9 m;
  - digitigrade proportions: `thigh`, `shin`, `ankle` and `foot` lengths;
  - palette entries `skin`, `suit`, `plate`, `accent`;
  - lods `[12000, 3000, 800]`;
  - one `[[clip]]` per name in the Global Constraints.
- [ ] **Step 4: Run it.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat(forge): Blender pipeline core and the skeleton standard`

### Task 2: Body, weights, materials and LODs

**Files:**
- Create:
  - `tools/blender/forge/body.py`
  - `tools/blender/forge/materials.py`
  - `tools/blender/forge/lod.py`
- Modify:
  - `forge/checks.py`: add `mesh(objs, spec)`
  - `forge/build.py`: add the stages
- Test: `tools/blender/forge/tests/test_body.py`

**Interfaces:**
- Consumes: `skeleton.build`, `rand.stream(seed, "body")`.
- Produces:
  - `body.build(spec, armature) -> bpy.types.Object`: one joined mesh,
    parented with armature modifier
  - `materials.apply(spec, obj)`
  - `lod.build(obj, budgets) -> list[Object]`: names `survivor_lod0..2`
  - `checks.mesh(lods, spec) -> list[str]`

**How to build it:**
- The body is a skin-modifier lattice following the bones, plus subdivision
  and voxel remesh. Crests and tail are extruded from the lattice. Suit
  plates, straps and pack are separate objects joined before weighting.
- Weights come from `ARMATURE_AUTO` with a context override. Then: limit
  total to 4, normalise, and clean below 0.01.

- [ ] **Step 1: Write the failing test.** It must assert:
  - triangle counts within the budgets;
  - every vertex has 1–4 weights summing to 1 ± 1e-3;
  - no vertex group outside `BONES`;
  - four materials named `skin`, `suit`, `plate` and `accent`;
  - the mesh bounding-box height is within 3 % of `height_m`;
  - building twice gives identical vertex positions. Use the hash of the
    rounded coordinates.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement** the three modules and the `checks.mesh` budget
  checks.
- [ ] **Step 4: Run it.** Expected: PASS. Also render a headless preview
  (Eevee, 512 px, front and side) to the scratchpad and look at it.
- [ ] **Step 5: Commit.** `feat(forge): skinned survivor body, materials and LODs`

### Task 3: Motion kit and locomotion clips

**Files:**
- Create:
  - `tools/blender/forge/motion/__init__.py`
  - `tools/blender/forge/motion/kit.py`
  - `tools/blender/forge/motion/locomotion.py`
- Modify: `forge/checks.py`, adding `clip(armature, action, clip_spec)`
- Test: `tools/blender/forge/tests/test_locomotion.py`

**Interfaces:**
- Produces:
  - `kit.two_bone_ik(...)`
  - `kit.phase(t, duty)`
  - `kit.follow(prev, target, stiffness)` for overlap on the tail, crests
    and spine
  - `kit.key_pose(armature, frame, pose: dict[str, quat|loc])`
  - `kit.reduce_keys(action, tolerance)`
  - `motion.build_all(spec, armature) -> list[Action]`, dispatching on
    `ClipSpec.family`
  - `locomotion.build(rig, clip_spec) -> Action`
  - each locomotion action carries `stride_m` as a custom property, which
    `export` writes into `extras`
  - `checks.clip(...) -> list[str]`, covering:
    - loop closure: first and last pose within 0.5° and 1 mm;
    - planted-foot speed below 0.05 m/s during stance, measured in the
      world frame with root motion removed;
    - duration greater than 0.

**How to build it:**
- Feet follow planted or swing trajectories, solved by IK onto a flat
  ground plane.
- The pelvis bobs and sways twice per cycle.
- Arms counter-swing.
- Tail and crests use `follow`.
- Each speed tier has its own parameters in `survivor.toml`: duty, stride,
  bounce and lean.

- [ ] **Step 1: Write the failing test.** For each of `idle`, `walk`, `run`,
  `sprint` and `crouch_walk`:
  - `checks.clip(...) == []`;
  - stride ordering: `walk` < `run` < `sprint`;
  - `idle` root drift below 1 mm;
  - `crouch_walk` pelvis at least 15 % lower than `walk`.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement** `kit.py` and `locomotion.py`.
- [ ] **Step 4: Run it.** Expected: PASS. Render a 6-frame contact sheet of
  `walk` and `run` and check it.
- [ ] **Step 5: Commit.** `feat(forge): motion kit and locomotion cycles`

### Task 4: Air and parkour clips

**Files:**
- Create:
  - `tools/blender/forge/motion/air.py`, for `jump`, `fall`, `land_soft`
    and `land_hard`
  - `tools/blender/forge/motion/parkour.py`, for `climb`, `mantle`,
    `slide` and `vault`
- Test: `tools/blender/forge/tests/test_air_parkour.py`

**Interfaces:**
- Consumes: `kit.*`, `checks.clip`.
- Produces: `build(rig, clip_spec) -> Action` per module.
- Durations and amplitudes come from the parameters in `survivor.toml`.
  `mantle` lasts 0.45 s and `slide` 0.8 s, matching
  `client/src/movement.rs` `MANTLE_TIME` and `SLIDE_TIME`.

- [ ] **Step 1: Write the failing test.** It must assert:
  - `checks.clip` is clean for all eight clips;
  - `mantle` duration is 0.45 ± 0.02 s;
  - `slide` duration is 0.8 ± 0.02 s;
  - the `land_hard` pelvis dip is greater than the `land_soft` dip;
  - `climb` loops;
  - during `mantle`, the hands stay within 5 cm of the ledge point at
    frames 0–40 %.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement** both modules.
- [ ] **Step 4: Run it.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat(forge): jump, fall, landings and parkour clips`

### Task 5: Combat and work clips

**Files:**
- Create:
  - `tools/blender/forge/motion/combat.py`, for `aim_rifle`, `fire`,
    `melee`, `hit_front`, `hit_back` and `die`
  - `tools/blender/forge/motion/work.py`, for `interact`, `dig` and `craft`
- Test: `tools/blender/forge/tests/test_combat_work.py`

- [ ] **Step 1: Write the failing test.** It must assert:
  - `checks.clip` is clean;
  - `fire` lasts at most 0.2 s and returns to the `aim_rifle` pose within
    1°;
  - the `hit_front` and `hit_back` spines bend in opposite directions;
  - `die` ends with the pelvis below 0.4 m and stays still over its last
    10 % of frames;
  - `dig` loops.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement** both modules.
- [ ] **Step 4: Run it.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat(forge): combat and work clips`

### Task 6: Export, determinism, committed asset and add-on

**Files:**
- Create:
  - `tools/blender/forge/export.py`
  - `tools/blender/forge/verify.sh`
  - `assets/models/survivor.glb`
  - `assets/models/survivor.contentid`
- Modify:
  - `tools/blender/universe_io.py`: add a "Build survivor" operator that
    runs `forge.build` in-session
  - `docs/blender.md`: add the pipeline section
  - `flake.nix`: add an `apps.forge` that runs the build
- Test: `tools/blender/forge/tests/test_export.py`

**Interfaces:**
- Produces:
  - `export.write(path, armature, lods, actions, spec)`, with fixed options:
    - every action exported as a separate glTF animation, NLA-free;
    - skinning on, no cameras or lights, Y-up;
    - scene extras: `{"forge": <pipeline version>, "blender": <version>,
      "stride_m": {clip: m}}`.
  - `verify.sh <spec>` builds twice and compares FNV-1a 64 hashes. It
    reuses the same algorithm as `procgen::gltf::content_id`, in Python.

- [ ] **Step 1: Write the failing test.** It must assert:
  - the exported file is below 1.5 MB;
  - it has exactly the clip names of the Global Constraints;
  - it has 3 meshes named `survivor_lod0..2` sharing one skin;
  - the joint names equal `BONES`;
  - `stride_m` exists for the locomotion clips.
- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement** `export.py` and `verify.sh`, then generate and
  commit `survivor.glb` and `.contentid`.
- [ ] **Step 4: Run it, plus `verify.sh`.** Expected: PASS, identical ids.
- [ ] **Step 5: Commit.** `feat(forge): deterministic survivor.glb export and Blender operator`

### Task 7: Game: load the survivor and choose clips

**Files:**
- Modify:
  - `Cargo.toml`: bevy features `bevy_gltf` and `bevy_animation`
  - `crates/universe-client/Cargo.toml`: `serde_json` dev-dependency
- Create:
  - `crates/universe-client/src/character/mod.rs`
  - `crates/universe-client/src/character/clips.rs` (pure)
  - `crates/universe-client/src/character/rig.rs` (Bevy)

**Interfaces:**
- Produces in `clips.rs`:
  - `enum Clip { Idle, Walk, Run, Sprint, CrouchWalk, Jump, Fall, LandSoft,
    LandHard, Climb, Mantle, Slide, Vault, AimRifle, Fire, Melee, HitFront,
    HitBack, Die, Interact, Dig, Craft }`, with `Clip::name(self) ->
    &'static str` matching the glTF names and `Clip::ALL`.
  - `struct BodyState { speed: f32, grounded: bool, crouched: bool,
    climbing: bool, mantling: bool, sliding: bool, aiming: bool,
    fall_speed: f32, dead: bool }`.
  - `fn locomotion_weights(speed: f32) -> [f32; 4]`, for idle, walk, run
    and sprint:
    - anchors at 0, 1.6, 4.5 and 7.5 m/s, linear between them;
    - clamped at the ends;
    - NaN is treated as 0.
  - `fn playback_rate(clip: Clip, speed: f32, stride_m: f32) -> f32`.
  - `fn select(state: &BodyState) -> Clip` for the base layer. Priority:
    1. `Die`
    2. `Mantle`
    3. `Slide`
    4. `Climb`
    5. `Fall`, when airborne and `fall_speed > 2`
    6. `Jump`
    7. `CrouchWalk`
    8. locomotion
  - `enum OneShot { Fire, Melee, HitFront, HitBack, LandSoft, LandHard,
    Interact }`, layered on top.
- Produces in `rig.rs`:
  - `SurvivorAssets` resource: scene, graph handle, a
    `HashMap<Clip, AnimationNodeIndex>`, and `stride_m`.
  - `spawn_survivor(commands, assets, lod) -> Entity`.
  - `drive` system: reads `BodyState` on an entity and sets blend weights
    and transitions.
  - The `.glb` is embedded with `embedded_asset!` and loaded from
    `embedded://`.

- [ ] **Step 1: Write the failing tests** in `clips.rs`:
  - `blend_weights_are_a_partition`: speeds 0, 0.8, 1.6, 3, 4.5, 6, 7.5,
    20, -1 and NaN give finite weights, each ≥ 0, summing to 1 ± 1e-5.
    Weights are `[1, 0, 0, 0]` at 0 and `[0, 0, 0, 1]` at 20.
  - `select_clip_priorities`:
    - dead with any other flags gives `Die`;
    - mantling while airborne gives `Mantle`;
    - sliding and aiming gives `Slide`;
    - airborne with `fall_speed` 1 gives `Jump`, and with 5 gives `Fall`;
    - grounded, crouched at speed 2 gives `CrouchWalk`.
  - `one_shot_returns_to_locomotion`: a modelled one-shot timer ends
    exactly at the clip duration and the base clip resumes.
  - `missing_clip_falls_back`: with a lookup missing `Vault`, the resolver
    returns `Idle`'s node.
  - `embedded_survivor_has_every_clip_and_bone`: parse the GLB JSON chunk
    with `serde_json`, then assert every `Clip::name` is in `animations`
    and every standard bone is in `nodes`.
- [ ] **Step 2: Run** `cargo test -p universe-client character`. Expected:
  FAIL.
- [ ] **Step 3: Implement** `clips.rs`, `rig.rs` and the plugin. Run
  `cargo deny check`.
- [ ] **Step 4: Run** the tests and clippy. Expected: PASS.
- [ ] **Step 5: Commit.** `feat(client): load the survivor and drive its animation graph`

### Task 8: Foot IK and aim

**Files:**
- Create:
  - `crates/universe-client/src/character/ik.rs` (pure solver and Bevy
    system)

**Interfaces:**
- Produces:
  - `fn two_bone(root: Vec3, mid: Vec3, end: Vec3, target: Vec3, pole: Vec3) -> (Quat, Quat)`:
    the rotation deltas for the upper and lower bones.
  - `fn foot_offset(ground_y_under_foot: f32, anim_foot_y: f32, max: f32) -> f32`.
  - `fn aim_split(pitch: f32) -> (f32, f32, f32)`: how the pitch splits
    across `spine_02`, `spine_03` and `head`, with shares of 0.3, 0.3 and
    0.4.
  - `fn lean(yaw_rate: f32, speed: f32) -> f32`: the roll of the spine into
    turns, `0.05 * yaw_rate * speed`, clamped to ±0.25 rad. It is applied
    to `spine_01`.
  - The `ik` system runs in `PostUpdate` after `AnimationSystems`:
    - raycasts both feet against `WorldGen` voxels;
    - lowers the pelvis by the larger drop, up to 0.35 m;
    - solves both legs, with the pole forward and digitigrade-aware;
    - applies the aim split.

- [ ] **Step 1: Write the failing tests:**
  - `ik_reaches_reachable_targets`: the end lands within 1 mm of the
    target.
  - `ik_unreachable_straightens`: a target beyond reach gives a straight
    chain toward it, with no NaN.
  - `ik_bends_toward_pole`.
  - `foot_offset_clamps`.
  - `aim_split_sums_to_pitch`.
  - `lean_clamps_and_is_zero_standing`.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** the solver and the system.
- [ ] **Step 4: Run.** Expected: PASS.
- [ ] **Step 5: Commit.** `feat(client): foot IK on uneven ground and aim with the camera`

### Task 9: Use the survivor everywhere; LOD; remove skins; verify live

**Files:**
- Modify:
  - `crates/universe-client/src/avatar.rs`: survivor in third person, and
    the body visible in first person with `head`, `crest_l` and `crest_r`
    scaled to 0 for the local camera
  - `crates/universe-client/src/peers.rs`: remote avatars become survivors,
    with `BodyState` from motion
  - `crates/universe-client/src/settings.rs`: remove `skin` (settings file
    and console), keeping old settings files loading (an unknown key is
    ignored)
  - `combat.rs`, `player.rs`, `interact.rs`: set the one-shot triggers
    (`Fire`, `HitFront`/`HitBack`, landings, `Dig`, `Interact`)
  - `crates/universe-export/src/main.rs`: drop `player`, and add `survivor`
    to copy the embedded asset
  - `README.md` and `docs/blender.md`

**Interfaces:**
- Produces: `fn lod_for(quality: Quality, distance: f32) -> usize`:
  - low: always 2;
  - medium: 1, or 2 beyond 20 m;
  - high and ultra: 0, then 1 beyond 15 m, then 2 beyond 40 m.

- [ ] **Step 1: Write the failing test** `lod_for_distance`, with the
  values above. Add a settings test that an old file containing `skin = 3`
  still loads.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** the wiring.
- [ ] **Step 4: Run all the gates.** Then do live checks, with screenshots
  on low and high:
  - first person looking down;
  - third person walk, run, jump, mantle, slide and aim;
  - two local peers.

  Then run the benchmark: `--exit-after 30 --no-vsync` on low and high,
  before and after. Expected: low frame time within 10 %.
- [ ] **Step 5: Commit.** `feat: everyone plays the survivor`
