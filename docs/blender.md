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
target/release/universe-export player 3 -o suit.glb        # the player's suit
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
