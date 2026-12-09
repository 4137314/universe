# Blender and the animation standard

Universe generates its creatures, animations and terrain from seeds. Blender
sees exactly the same content through glTF 2.0, the format both sides
already speak.

## One source of truth

- **Poses**: `universe_procgen::anim::pose(model, state)` is a pure function.
  The game calls it every frame. The exporter samples it into keyframes.
  Peers exchange only the small `AnimState` (walk phase, stride, time,
  action), never bone data.
- **Clips**: every model has the same standard clips: `idle` (one breath,
  3 s), `walk` (one looping cycle, 1.6 m), `hit` (0.35 s), `die` (0.7 s)
  and `attack` (a 0.5 s lunge), all at 30 fps.
- **Rigs**: each model is a set of rigid parts, and each part is a glTF node
  under the model's root. Limbs pivot on their top edge. The root carries
  whole-body motion (flinch, fall).
- **Terrain**: `low` and `medium` draw voxel cubes. `high` and `ultra` draw
  surface-nets ground (`universe_procgen::smooth`). Both are pure functions
  of the planet seed plus the player's edits.

## Determinism and the network

Exports are byte-for-byte deterministic. `universe-export` prints a content id
(FNV-1a 64) for every file. Two peers holding the same seed hold the same
bytes. On the network a mesh or voxel chunk is never sent whole: a world is
its seed plus its edit log, and anything derived from them is rebuilt
locally. The content id lets peers name and check derived files cheaply.
FNV-1a catches accidents only. It is not a defence against a malicious peer,
so anything a peer cannot rebuild must be checked with a cryptographic hash.

## Using it

```bash
cargo build --release -p universe-export
target/release/universe-export creature 42 -o ix.glb       # alien + 5 clips
target/release/universe-export survivor -o survivor.glb    # the survivor, as embedded in the game
target/release/universe-export chunk 7 -14 0 -32 --smooth -o ground.glb
```

In Blender (4.2+, tested on 5.2.3), go to Edit > Preferences > Add-ons >
Install from Disk and pick `tools/blender/universe_io.py`. After that,
File > Import > Universe generates and imports content by seed.
`nix develop .#art` gives a shell with Blender and the toolchain.

## Rules for new content

1. Generate from `Seed`s only, never from time or thread RNGs.
2. Animate through `anim::pose`. A new motion goes there, with a test, so
   the game, the export and every peer get it at once.
3. Keep the low presets working. Smooth ground, native resolution and
   other modern effects are additions for `high` and `ultra`.

## forge: the survivor, built by Blender

The protagonist is the same for everyone: an alien survivor built by
Blender, headless, from `assets/specs/survivor.toml`. The scripts in
`tools/blender/forge/` produce `assets/models/survivor.glb`, which is
committed, so building the game never needs Blender.

The pipeline runs these stages in order:

| Stage | Module | What it does |
|-------|--------|--------------|
| Spec | `spec.py` | Reads the TOML: seed, proportions, palette, LOD budgets, the clip list |
| Skeleton | `skeleton.py` | The **skeleton standard** (35 bones). The game addresses bones by these names. Blender is Z-up facing +Y, which exports as glTF Y-up facing -Z. |
| Body | `body.py` | A skin-modifier sculpt over the bones with heat weights (≤ 4 influences), plus rigid suit pieces, each weighted to one bone |
| Materials | `materials.py` | Skin, suit, plate and glowing accent |
| LOD | `lod.py` | 12k / 3k / 800 triangle LODs on the same rig |
| Motion | `motion/` | One module per family: `locomotion`, `air`, `parkour`, `combat`, `work` |
| Export | `export.py` | Fixed glTF options: one animation per clip, one skin, scene extras with versions and `stride_m` |

**Motion.** The motion modules describe a `posture.Body` per frame:
- where the pelvis goes;
- where feet and hands go, placed with IK;
- free rotations for everything else.

Locomotion clips play in place: planted feet slide back at exactly the
clip's ground speed, so they stick to the ground when the game moves the
character at `stride_m / duration`.

**Determinism.** All randomness comes from `rand.stream(seed, stage)`, and
Blender starts from factory settings. `verify.sh` builds twice and compares
FNV-1a content ids.

**Checks.** `tests/run.sh` runs the checks headless:
- skeleton and mesh budgets;
- weights;
- loop closure;
- no foot slip (< 0.05 m/s while planted);
- clip-specific poses;
- export size and names.

```bash
nix shell nixpkgs#blender -c tools/blender/forge/tests/run.sh   # all checks
nix run .#forge                                                 # rebuild survivor.glb (+ .contentid)
BLENDER=blender tools/blender/forge/verify.sh assets/specs/survivor.toml assets/models/survivor.glb
blender -b --factory-startup -P tools/blender/forge/preview.py -- \
  --spec assets/specs/survivor.toml --out /tmp/look --clip walk --clip run   # contact sheets (Cycles, CPU)
```

**Editing.** Change the spec, or add a clip family module, then rebuild,
run the checks and commit the new `.glb` with its `.contentid`. In Blender,
Add > Universe character (forge) builds the same thing in your session so
you can look at it and tweak it. The spec stays the source of truth.
