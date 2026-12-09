# Animation and moveset: design

**Status:** draft, awaiting approval.
**Roadmap position:** project 1 of the rework the user asked for on 2026-12-09.

| # | Project |
|---|---------|
| 1 | **animation base, acrobatics, combat** (this document) |
| 2 | 25 cm voxel engine with LOD and structural collapse |
| 3 | advanced climbing, wall-run and grappling hook on the new grid |
| 4 | aliens, biomes, weapons, sci-fi HUD, skill tree, sandbox spawn menu |

## Intent

The user is making a high-quality sci-fi indie in 3D pixel art. Today's movement reads as "Minecraft". They want animation that feels top-tier in two ways at once:
- **weight and rhythm:** strong poses, anticipation, impacts that land;
- **fluid realism:** no pops, no sliding feet, bodies that carry momentum.

The moveset should be rich: rolls, front flips and backflips, dodges, and combat skills. Moves unlock gradually in survival and are all available in the sandbox.

The canvas is 180–270 px tall on Low/Medium. Silhouette and timing therefore matter more than finger detail. Every pose must read as a clear shape at that size.

## Goals

1. **Runtime animation layer.** Fluidity comes from the runtime, on top of the authored clips:
   - **Inertialized transitions.** When the shown clip changes, the pose difference is decayed per bone, instead of cross-fading between two playing clips.
   - **Upper/lower body masking.** You can fire, reload or swap while running.
   - **Springs.** Damped springs on head, weapon and camera give secondary motion.
   - **Hitstop.** A melee hit freezes the attacker's and the victim's poses, plus the camera, for 40–90 ms, scaled by damage.
   - **Camera kick and shake.**
2. **Acrobatics.**
   - **Dodges:** forward roll, side dodge left/right, back hop.
   - **Aerial flips:** front flip, backflip, side flip left/right.
   - **Landing roll** from height, which cuts fall damage.
   - **Vault** over a low obstacle while sprinting. The clip exists today but nothing plays it.
   - The existing slide, climb and mantle are kept and polished.
3. **Combat.**
   - **Melee:** a light combo of 3 hits, and a heavy attack (charge, then release).
   - **Dodge:** invulnerability frames, plus a *perfect dodge* window before an incoming hit.
   - **Ranged:** procedural recoil on fire; reload; swap (holster, then draw).
   - **Graded hit reactions:** flinch, stagger, knockdown, then get-up.
   - **Directional deaths:** front and back.
4. **First person as well as third person.**
   - During rolls and flips the first-person camera rides the head bone's rotation.
   - A setting, "acrobatic camera" (full / reduced / off), scales this for comfort. It is off for motion-sick players.
5. **Peers see the moves.** The network pose carries the current move, so a peer's backflip is drawn as a backflip.
6. **Moves are learned.**
   - A new **athletics** domain in the existing knowledge graph holds the moves. They are learned by doing, through a new `ActionKind::Move`.
   - In the sandbox and in legacy worlds, everything is known.
   - When a move is locked, its input falls back to the basic action: jump instead of flip, step instead of roll.

## Non-goals (later projects)

- Wall-run, advanced ledge climbing, grappling hook: project 3. They need the 25 cm grid.
- Alien animation: project 4. Aliens stay procedural rigid parts until then.
- The graphical skill tree: project 4. Athletics shows in the existing knowledge pane until then.
- Motion capture. The user chose hand-authored clips.

## Anti-goals

- **Foot sliding or T-poses.** A missing clip still falls back to idle (`fallback`).
- **Animation that decides physics.** The game owns position, velocity and collision, so p2p stays deterministic. Clips are authored to match the game's move timings and distances, and do not drive them.
- **Input lag.** A move starts on the frame its key is pressed. Anticipation lives in the first frames of the clip, not in a delay.
- **A slower Low preset on the T480.** The runtime layer costs O(bones ≤ 48) per visible character per frame. The LOD 2 survivor skips springs and inertialization.

## Constraints

- **Toolchain:** Rust 1.97.1, Bevy 0.20.1, Nix.
- **Authoring:** clips are authored in `tools/blender/forge/motion/*.py` and built by `nix run .#forge`, which uses the pinned Blender. The result goes to `assets/models/survivor.glb` plus its `.contentid`. Each clip is listed in `assets/specs/survivor.toml`.
- **Skeleton:** the forge skeleton and its 48-bone budget (`checks.py`) are unchanged.
- **Gates:** fmt, clippy `-D warnings` (pedantic), nextest, doc, typos, taplo, deny.
- **Old saves** keep loading. **Protocol:** `PROTOCOL_VERSION` bumps, because the gossip topic includes it, so old and new clients don't mix.
- **No thread RNG or time** in anything peers must agree on.

## Approaches considered

The user picked **A**.

| | Approach | Trade-off |
|-|----------|-----------|
| **A** | Every clip authored by hand in the forge scripts, as today | Full control, one consistent style, no licence risk. Realism depends on authoring quality, and every move costs work. |
| B | Free motion capture retargeted to the skeleton | Natural motion, but the licence is unverified (the CMU site's certificate failed). Few acrobatic or combat takes, less weight, plus cleanup work. |
| C | Hybrid: hand-authored impact moves, mocap locomotion | Best of both, but carries B's licence question. |

**My call, on top of A:** the runtime layer (goal 1). Without it, hand-authored clips joined by cross-fades read stiff; the "fluid realism" half of the request comes from inertialization, masking and springs.

## Design

### One source of truth for move timing

A new `assets/moves.toml` lists every move. Each entry gives:
- `id`, and `clip` (the clip name);
- `duration` (s), `distance` (m), `height` (m, for flips);
- `iframes`, as start and end in seconds;
- `cancel`: the time from which another move may interrupt it;
- `stamina`;
- `node`: the knowledge node that unlocks it.

Three things read this file:
- **The game** (`include_str!`), for timings, invulnerability and canceling.
- **The forge** (Python `tomllib`), so clip lengths and displacements match.
- **A test**, which checks that every `clip` exists in `survivor.toml` and every `node` exists in the graph.

This replaces today's "durations match the game" comments in `parkour.py`.

### Move state machine (pure, in `universe-procgen`)

A new `universe-procgen/src/moves.rs` defines `MoveState { current: Option<(MoveId, elapsed)>, combo: u8, buffered: Option<Input> }`, with:
- `fn step(state, input, ctx, dt) -> (MoveState, Effects)`. Here `ctx` holds grounded, sprinting, speed, height fallen, stamina and known moves. `Effects` holds velocity impulses, iframe flags, hit windows, stamina cost and the camera roll target.
- **Input buffering:** 150 ms.
- **Combo windows.**
- **Cancel rules:** a dodge cancels any attack after its `cancel` time, and an attack cannot cancel a dodge.
- **Fallbacks for locked moves.**

It is tested without Bevy, like `clips.rs` today.

### Inputs (defaults, rebindable in `keymap.rs`)

| Action | Default | Use |
|--------|---------|-----|
| Dodge | Left Alt | Direction keys pick the dodge. Pressed in the air, it does a side flip. |
| Melee | F | Tap for the light combo; hold to charge the heavy attack. |
| Reload | R | |
| Jump | (existing) | Jump while sprinting = front flip. Jump while holding Back = backflip. |

The builder checks these keys against existing bindings and resolves any clash.

### Runtime layer (in `universe-client/src/character/`)

- **`inertia.rs`.** When `drive` changes the shown clip, record each bone's offset between the old pose and the new pose's first frame. Each frame after the animation player has run, add the offset times a decay with a ~0.1 s half-life. Fire and hit one-shots use a shorter half-life.
- **Masks.** Bevy 0.20 animation graph masks: upper-body one-shots (fire, reload, swap, melee while running) play over a locomotion lower body.
- **`spring.rs`.** Critically damped springs on head look, weapon offset and camera. They are driven by acceleration and yaw rate (already computed as `yaw_rate`).
- **Hitstop.** A `Hitstop { left }` resource pauses the animation players of the involved characters, and the camera shake, for its duration. Physics and network keep running.
- **Camera.** In first person, during moves with a `camera_roll`, the camera applies the head bone's rotation, scaled by the acrobatic-camera setting.

### Clips to author (A)

| Group | Clips |
|-------|-------|
| new | `roll_forward`, `dodge_left`, `dodge_right`, `dodge_back`, `flip_front`, `flip_back`, `flip_left`, `flip_right`, `land_roll`, `melee_1`, `melee_2`, `melee_3`, `heavy_charge` (loop), `heavy_release`, `reload`, `holster`, `draw`, `stagger`, `knockdown`, `get_up`, `die_back` |
| polished | `jump`, `fall`, `land_soft`, `land_hard`, `slide`, `vault`, `mantle`, `climb`, `fire`, `hit_front`, `hit_back`, `die` |

That is 21 new clips, bringing the total to 43.

Authoring principles go into `kit.py` helpers:
- **Anticipation:** a counter-movement of ≥ 3 frames before every action.
- **Arcs:** limb ends move on curves, not lines.
- **Overshoot and settle:** a spring on stops.
- **Silhouette:** limbs clear of the torso at key poses, readable at 180 px.
- **Ease curves:** no linear keys.

New forge checks:
- per clip, foot sliding during ground contact stays under 2 cm;
- the clip duration equals the `moves.toml` duration within one frame;
- the root displacement equals `distance` within 5 %.

### Network

- `GameMessage::Pose` gains `act: u8` (the move id, 0 = none) and `act_t: u16` (ms into the move).
- Peers drive `BodyState` and the layer from it. `peers.rs` stops guessing from velocity alone when `act` ≠ 0.
- `PROTOCOL_VERSION` bumps.

### Learning moves

New `assets/knowledge/athletics.toml`, with `ActionKind::Move` (`what` = the move id or a context event like `fall_3m`). The starting mind knows:
- **Basics:** roll, side dodges, back hop, vault, slide, climb, mantle, light melee hit 1.

Learned by doing:

| Node | Learned by |
|------|------------|
| `landing_roll` | 5 landings from ≥ 3 m |
| `flips` (front) | 20 sprint jumps |
| `backflip` | 10 front flips |
| `aerial_dodge` (side flips) | 10 backflips |
| `combo` (melee 2–3) | 15 first hits |
| `heavy_strike` | 10 full combos |
| `perfect_dodge` | 10 dodges under attack |

Each node gets a short real-world summary, for example the physics of a roll spreading impact over time. That fits the knowledge pane's tone.

### Order of work (each a plan task with tests)

1. `moves.toml`, `moves.rs` state machine, inputs, gating (`ActionKind::Move`, `athletics.toml`). Placeholder playback uses existing clips.
2. Runtime layer: inertialization, masks, springs, hitstop, camera.
3. Forge: kit principles, checks, and the 21 new clips plus polish. Rebuild `survivor.glb`.
4. Combat wiring: iframes, perfect dodge, combo hit windows, graded reactions, recoil, reload/swap.
5. Network `act`, and the peer drive.
6. Live check: screenshot each move in third and first person, on Low, on the T480.

## Builder-check rulings (my calls, for the user to check)

1. **Aliens strike in discrete blows.**
   - Today's continuous drain (`combat.rs::strike`) becomes telegraphed attacks. The procedural `Action::Attack` (already in `anim.rs`) plays a windup of 0.5 s ± 0.15 s, then the hit lands on a hit frame, for `damage` by species size.
   - This is what i-frames, the perfect dodge (last 0.2 s of the windup), graded reactions and damage-scaled hitstop act on.
   - It is the only alien AI change in this project.
2. **Melee hits aliens only.** There is no player-versus-player damage, so no new network message is needed: the survival design keeps players apart early on. Hitstop freezes an alien by pausing its procedural animation time.
3. **Stamina is new.**
   - It is a separate pool from suit energy: 100 points, regenerating 25/s after 0.8 s without spending. It is not saved; it is full on load.
   - It shows as a thin bar under the vitals.
   - A move without enough stamina falls back to the basic action.
4. **Reload is real.**
   - `ballistics::Weapon` gains `magazine` (rounds). Firing is blocked when the magazine is empty, and a reload refills it from cargo over the clip's duration.
   - Swap delays the new weapon's first shot by holster + draw (0.25 + 0.3 s).
   - Magazine contents are not saved; they are full on load.
5. **Old amnesia saves keep their moves.** On load, any non-legacy mind missing the athletics basics gets them, so slide, climb, mantle and vault stay available. Athletics nodes are left out of the seeded memory pool, so existing seeds roll the same memories.
6. **The local player always gets the full runtime layer**, on every preset. Only LOD 2 *peers* skip springs and inertialization.
7. **The landing roll is player-timed.** Press Dodge within 0.25 s before ground contact. Once the node is known, this cuts fall damage to 40 %. Without the node, the press does nothing special.
8. **Reactions go over the network too.**
   - `moves.toml` also lists reactions and deaths with `kind = "reaction"`, no node and no stamina. The acceptance rule "every move has a node" applies to `kind = "move"` only.
   - Combo steps are separate entries (`melee_1..3`).
   - `act` is a u8, so ids fit with room to spare.

## Acceptance

- Every move in `moves.toml` has a clip, a node, and a test of its state-machine path: start, cancel, fallback when locked.
- Forge checks pass for all 43 clips: bone budget, foot sliding, duration, distance.
- The game holds ≥ 30 fps on Low on the T480, with 4 survivors on screen doing moves. Measured with `--perf`.
- A peer's backflip shows as a backflip.
- Sandbox: every move works from the start. Survival: only the basics until learned.
- Old saves load. Legacy minds know all athletics.

## Left to the builder

- Exact key choices where the defaults clash.
- The exact half-lives and spring constants, tuned live.
- How Bevy 0.20 masks are wired: groups in the graph, or mask bits per bone. It must be checked against the installed Bevy source, not guessed.
