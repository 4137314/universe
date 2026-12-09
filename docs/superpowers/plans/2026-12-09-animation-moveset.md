# Animation and Moveset Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rolls, dodges, flips, a landing roll, vaults, a melee combo, a heavy strike, reload/swap and graded hit reactions. They come with hand-authored clips, a runtime fluidity layer, and learn-by-doing unlocks. Peers see every move.

**Architecture:**
- **Timings:** one `assets/moves.toml`, read by the game, the forge and the tests.
- **Logic:** a pure state machine (`procgen::moves`) decides moves and their effects. The client applies those effects to the body, vitals and combat.
- **Animation:** the rig shows the move's clip, then the runtime layer adds inertialization, an upper-body mask, springs, hitstop and the camera roll.
- **Clips:** authored in `tools/blender/forge/motion`.

**Tech Stack:** Rust 1.97.1, Bevy 0.20.1 (`AnimationGraph::add_clip_with_mask`, `add_target_to_mask_group`), Blender via `nix run .#forge`, Python `tomllib`.

**Spec:** `docs/superpowers/specs/2026-12-09-animation-moveset-design.md`. Its "Builder-check rulings" section is binding.

## Global Constraints

- **Gates:** `cargo fmt --all --check`, `typos`, `taplo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --workspace`, `cargo deny check`. Run them inside `nix develop`.
- **Determinism:** no thread RNG or wall time in anything peers agree on. Alien windup jitter comes from `splitmix64` of the alien's rng.
- **Performance:** ≥ 30 fps on Low on the T480 with 4 survivors doing moves (`--perf`).
- **Saves:** old saves load. Legacy minds know everything. Non-legacy minds get the innate nodes on load.
- **Protocol:** `universe_core::PROTOCOL_VERSION` += 1 (Task 7).
- **Clippy:** `too_many_lines` is 100 and `too_many_arguments` is 7. Use `#[allow(..., reason)]` directly above Bevy systems only.

## Review Focus

1. **A move pressed during another move's non-cancel window:** it is buffered for 150 ms, not dropped and not started early (`buffered_input_starts_when_cancel_opens`).
2. **Stamina runs out mid-combo:** the next step falls back (no move), with no negative stamina (`no_stamina_falls_back`).
3. **Dying during a flip or roll:** death wins at once; the move is cleared and `die`/`die_back` plays (`death_interrupts_any_move`).
4. **A peer that sends an unknown `act` id** (newer table): it is ignored and drawn as locomotion, with no panic (`unknown_act_is_ignored`).
5. **The landing-roll press window:** pressing 0.3 s before ground contact does not roll, 0.2 s does, and with the node unknown it never does (`landing_roll_window`).

---

### Task 1: Move table and state machine (procgen)

**Files:**
- Create: `assets/moves.toml`, `crates/universe-procgen/src/moves.rs`
- Modify: `crates/universe-procgen/src/lib.rs`

**Interfaces (produces):**
```rust
pub enum MoveId { Roll, DodgeLeft, DodgeRight, DodgeBack, FlipFront, FlipBack, FlipLeft, FlipRight,
  LandRoll, Vault, Melee1, Melee2, Melee3, HeavyCharge, HeavyRelease, Reload, Holster, Draw,
  HitFront, HitBack, Stagger, Knockdown, GetUp, Die, DieBack }
impl MoveId { pub const ALL: [MoveId; 25]; pub fn id(self) -> &'static str /* snake_case */;
  pub fn act(self) -> u8 /* 1-based index in ALL */; pub fn from_act(u8) -> Option<MoveId>; }
pub enum Kind { Move, Reaction }
pub struct MoveSpec { pub id: MoveId, pub kind: Kind, pub clip: String, pub duration: f32,
  pub distance: f32, pub height: f32, pub iframes: Option<[f32; 2]>, pub cancel: f32,
  pub stamina: f32, pub node: Option<String>, pub camera_roll: [f32; 2] /* turns: pitch, roll */ }
pub struct MoveTable; impl MoveTable { pub fn embedded() -> &'static MoveTable; pub fn get(&self, MoveId) -> &MoveSpec; }
pub struct Input { pub dir: [f32; 2] /* local x right, y forward; zero if none */, pub jump: bool,
  pub dodge: bool, pub melee_pressed: bool, pub melee_held: bool, pub melee_released: bool, pub reload: bool }
pub struct Ctx { pub grounded: bool, pub sprinting: bool, pub stamina: f32, pub dead: bool,
  pub seconds_to_ground: Option<f32>, pub knows: fn-like (use a `&dyn Fn(&str) -> bool`) }
pub struct Hit { pub damage: f32, pub reach: f32 }
pub struct Effects { pub started: Option<MoveId>, pub velocity: Option<[f32; 3]> /* local m/s */,
  pub invulnerable: bool, pub hit: Option<Hit>, pub stamina: f32, pub plain_jump: bool, pub landing_roll: bool }
#[derive(Default)] pub struct MoveState { pub current: Option<(MoveId, f32)>, combo: u8, buffered: Option<(Input, f32)>, armed_roll: f32 }
impl MoveState { pub fn step(&mut self, t: &MoveTable, input: &Input, ctx: &Ctx, dt: f32) -> Effects;
  pub fn react(&mut self, t: &MoveTable, damage: f32, from_behind: bool, dead: bool) -> MoveId; }
pub const STAMINA_MAX: f32 = 100.0; pub const STAMINA_REGEN: f32 = 25.0; pub const STAMINA_DELAY: f32 = 0.8;
pub const BUFFER: f32 = 0.15; pub const LANDING_WINDOW: f32 = 0.25; pub const LANDING_FACTOR: f32 = 0.4;
```

**`moves.toml` values** (duration s / distance m / height m / iframes / cancel / stamina / node / camera_roll):

| move | duration | distance | height | iframes | cancel | stamina | node | camera_roll |
|------|----------|----------|--------|---------|--------|---------|------|-------------|
| roll | 0.7 | 3.0 | 0 | 0.05–0.4 | 0.5 | 20 | body_control | [1, 0] |
| dodge_left, dodge_right | 0.45 | 2.2 | 0 | 0.05–0.3 | 0.3 | 15 | body_control | [0, 0] |
| dodge_back | 0.4 | 1.8 | 0 | 0.05–0.3 | 0.3 | 15 | body_control | [0, 0] |
| flip_front | 0.75 | 3.5 | 1.2 | 0.1–0.5 | 0.6 | 25 | flips | [1, 0] |
| flip_back | 0.8 | 2.0 | 1.3 | 0.1–0.5 | 0.65 | 25 | backflip | [-1, 0] |
| flip_left | 0.6 | 2.5 | 0.9 | 0.1–0.45 | 0.5 | 25 | aerial_dodge | [0, -1] |
| flip_right | 0.6 | 2.5 | 0.9 | 0.1–0.45 | 0.5 | 25 | aerial_dodge | [0, 1] |
| land_roll | 0.6 | 2.0 | 0 | none | 0.45 | 0 | landing_roll | [1, 0] |
| vault | 0.5 | 2.0 | 0 | none | 0.4 | 10 | body_control | [0, 0] |
| melee_1 | 0.35 | 0.3 | 0 | none | 0.2 | 8 | body_control | [0, 0] |
| melee_2 | 0.38 | 0.3 | 0 | none | 0.22 | 10 | combo | [0, 0] |
| melee_3 | 0.55 | 0.5 | 0 | none | 0.4 | 12 | combo | [0, 0] |
| heavy_charge | 1.0 (loop, max charge) | 0 | 0 | none | 0 | 0 | heavy_strike | [0, 0] |
| heavy_release | 0.6 | 0.6 | 0 | none | 0.45 | 25 | heavy_strike | [0, 0] |
| reload | 1.2 | 0 | 0 | none | 1.2 | 0 | (none) | [0, 0] |
| holster | 0.25 | 0 | 0 | none | 0.25 | 0 | (none) | [0, 0] |
| draw | 0.3 | 0 | 0 | none | 0.3 | 0 | (none) | [0, 0] |

- **Reactions** (`kind = "reaction"`, no node, no stamina, no iframes): hit_front 0.3, hit_back 0.3, stagger 0.7, knockdown 1.0, get_up 0.9, die 1.2, die_back 1.2.
- **Melee damage:** 15 / 18 / 25, reach 1.8 m. Heavy damage = 20 + 25 × charge (charge 0–1), reach 2.0 m.

**`step` rules:**
- **Death:** dead → current = None, no effects.
- **Cancel windows:** while a move runs and `elapsed < cancel`, a new input is buffered (kept ≤ `BUFFER` s). Once `elapsed ≥ cancel`, the buffered input or a new one may start a move. Dodges may cancel attacks after the attack's `cancel` time; attacks never cancel dodges.
- **Choosing a move:**
  - Dodge on the ground picks by `dir`: forward or none → roll, ±x → dodge_left/right, back → dodge_back.
  - Dodge in the air picks flip_left or flip_right by `dir.x` sign, defaulting to right.
  - Jump while grounded: with sprinting and forward → flip_front; with back held → flip_back. Otherwise `plain_jump = true`.
  - A melee tap runs the combo: 1 → 2 → 3, then back to 1. The combo resets 0.5 s after a step ends.
  - Melee held 0.25 s → heavy_charge; released → heavy_release with charge = held / 1.0, capped at 1.
- **Locked moves:** if `!knows(node)`, the move does not start. A jump becomes `plain_jump`; a dodge on the ground becomes nothing; a melee beyond the known step restarts at melee_1.
- **Stamina:** a move whose stamina is more than `ctx.stamina` does not start, with the same fallback. `Effects.stamina` = cost spent.
- **Velocity:** set on the first frame only, = `distance / duration` along the move's direction. Flips add a vertical start speed `v = sqrt(2·g·height)`, with g = 25 voxels/s² (check `physics.rs` for the real constant and use it).
- **`invulnerable`** = elapsed is inside the move's iframes.
- **`hit`** is emitted once, at 50 % of duration, for melee and heavy_release.
- **Landing roll:**
  - Dodge pressed while airborne with `seconds_to_ground ≤ LANDING_WINDOW` and `knows("landing_roll")` arms it: `armed_roll` = LANDING_WINDOW.
  - On the frame `grounded` turns true while armed > 0, it starts land_roll and sets `landing_roll = true`.
  - The client then multiplies fall damage by `LANDING_FACTOR`.
- **`react`:**
  - dead → Die, or DieBack if from_behind.
  - damage ≥ 35 → Knockdown, followed by GetUp when it ends.
  - ≥ 15 → Stagger.
  - else → HitFront, or HitBack if from_behind.
  - A reaction replaces any current move.

- [ ] **Step 1: Write failing tests in `moves.rs`:**
  - `table_matches_the_enum`: every `MoveId` has exactly one entry and the ids are equal.
  - `act_round_trips`, `unknown_act_is_ignored`: `from_act(0)` and `from_act(200)` are `None`.
  - `dodge_direction_picks_the_move`.
  - `sprint_jump_flips_only_when_known`.
  - `buffered_input_starts_when_cancel_opens`.
  - `no_stamina_falls_back`.
  - `combo_cycles_and_resets`.
  - `heavy_charge_scales_damage`.
  - `iframes_follow_the_table`.
  - `hit_fires_once_mid_swing`.
  - `death_interrupts_any_move`.
  - `landing_roll_window`.
  - `reactions_grade_by_damage`.
- [ ] **Step 2:** `cargo test -p universe-procgen moves`. Expected: fails to compile (no `MoveId`).
- [ ] **Step 3:** Implement `moves.toml` and `moves.rs`. Parse with serde, using `deny_unknown_fields`.
- [ ] **Step 4:** Run the tests. Expected: all pass. Then run all gates.
- [ ] **Step 5:** Commit `feat(moves): one table of moves and a state machine that picks them`.

### Task 2: Athletics knowledge

**Files:**
- Create: `assets/knowledge/athletics.toml`
- Modify: `crates/universe-procgen/src/knowledge.rs` (+ its test helpers)

**Interfaces:**
- `ActionKind::Move`: `what` is a move id or an event (`land_3m`, `dodge_under_attack`, `full_combo`, `sprint_jump`).
- `Node.innate: bool` (`#[serde(default)]`).
- `DOMAINS` gains `"athletics"` (10 entries).
- `Mind::grant_innate(&mut self, graph)`.
- `Mind::starting` also grants innate nodes. Its memory pool excludes `domain == "athletics"`.

**Nodes:**

| node | requires | innate | learned by | xp |
|------|----------|--------|------------|----|
| `body_control` | none | yes | — | — |
| `landing_roll` | body_control | | Move `land_3m` | 5 |
| `flips` | body_control | | Move `sprint_jump` | 20 |
| `backflip` | flips | | Move `flip_front` | 10 |
| `aerial_dodge` | backflip | | Move `flip_back` | 10 |
| `combo` | body_control | | Move `melee_1` | 15 |
| `heavy_strike` | combo | | Move `full_combo` | 10 |
| `perfect_dodge` | body_control | | Move `dodge_under_attack` | 10 |

Each node has a title and a 1–2 sentence real-physics summary (impulse spread over time, angular momentum, and so on). No recipes.

- [ ] **Step 1: Failing tests:**
  - `athletics_basics_are_innate`: a starting mind knows `body_control` and not `flips`.
  - `memories_ignore_athletics`: for seeds 0..64, `Mind::starting(g, s)`'s non-athletics known set equals what it was before. Compare against a copy of the old pool filter inside the test.
  - `grant_innate_migrates_old_minds`.
  - `doing_learns_moves`: 20 × `act(Move, "sprint_jump")` → knows `flips`.
  - The existing reachability test still passes with the athletics domain included (moves are always doable).
- [ ] **Step 2:** Run. Expected: compile failure (`ActionKind::Move`).
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** All procgen tests and the gates pass.
- [ ] **Step 5:** Commit `feat(knowledge): athletics, learned by doing`.

### Task 3: Moves in the client (inputs, stamina, body, fall damage, clip selection)

**Files:**
- Modify: `keymap.rs` (`Action::Dodge` = AltLeft, `Action::Melee` = KeyF, `Action::Reload` = KeyR)
- Modify: `vitals.rs` (`stamina` and its regen, plus `land(speed, factor)`)
- Modify: `movement.rs`, `player.rs` (a `Moves(MoveState)` resource for the local player), `avatar.rs`
- Modify: `character/clips.rs` (21 new `Clip` variants, `BodyState.act: Option<MoveId>`, `select` returns the move clip when `act` is Some)
- Modify: `hud.rs` (stamina bar under H2O, same style), `knowledge.rs` (`learn` on Move events), `session.rs` (`grant_innate` on restore)

**Interfaces:**
- `Clip::for_move(MoveId) -> Clip`.
- `Vitals { stamina }` plus `spend_stamina(f32) -> bool`.
- `pub(crate) struct Moves { pub state: MoveState, pub invulnerable: bool }`.

**Rules:**
- In sandbox and legacy minds, `knows` returns true.
- A move's velocity replaces the horizontal body velocity on its first frame, plus a vertical impulse for flips. While a dodge or roll runs, horizontal input is ignored.
- Learn-by-doing events are emitted:
  - `sprint_jump` on a plain sprint jump;
  - `land_3m` on a landing after falling ≥ 3 m;
  - the move id when a move starts;
  - `full_combo` when melee_3 lands.
- Fall damage uses `LANDING_FACTOR` when `landing_roll`.

- [ ] **Step 1: Failing tests:**
  - `clips.rs`: `moves_select_their_clip`, `dead_beats_moves`.
  - `vitals.rs`: `stamina_regens_after_delay`, `landing_roll_cuts_fall_damage`.
  - `keymap.rs`: `new_actions_have_free_defaults`, meaning no two actions share a default key.
- [ ] **Step 2:** Run. Expected: compile failure.
- [ ] **Step 3:** Implement. Clips missing from the glb fall back to idle through the existing `fallback`.
- [ ] **Step 4:** All tests and gates pass.
- [ ] **Step 5:** Commit `feat(moves): dodge, roll, flip and vault in game, with stamina`.

### Task 4: Combat (alien blows, iframes, perfect dodge, melee, reactions, hitstop, magazines)

**Files:**
- Modify: `crates/universe-client/src/combat.rs`, `crates/universe-procgen/src/ballistics.rs` (`magazine: u16`, from real designs), `inventory.rs` (loaded rounds per hotbar weapon, not saved)

**Interfaces:**
- `procgen::moves::AlienBlow { windup: f32, damage: f32 }` and `fn blow(alien_rng: u64, size: f32) -> AlienBlow`:
  - windup = 0.5 ± 0.15 s, from `splitmix64`;
  - damage = 10 × size.
- `fn perfect(dodge_started_before_hit: f32) -> bool`: true when the dodge started ≤ 0.2 s before the hit.
- `#[derive(Resource)] Hitstop { left: f32 }`, with `fn hitstop_for(damage) -> f32` = (40 + damage) ms, capped at 90 ms.

**Rules:**
- **Hostile aliens in reach:** each starts a blow, playing `Action::Attack` over the windup. The hit lands at the windup's end only if the player is still in reach.
- **Invulnerable player:** no damage. If the dodge was perfect, apply hitstop and the `dodge_under_attack` event.
- **Player hit:** apply damage, then `react()`.
- **Player melee:** a `hit` damages the nearest hostile or neutral alien within reach in the facing cone (cos ≥ 0.5), and applies hitstop. The alien's procedural animation time pauses for the hitstop.
- **Fire:** blocked when the magazine is 0; the HUD shows "reload".
- **Reload** takes 1.2 s and moves cartridges from cargo to the magazine.
- **Swap:** changing hotbar slot plays holster then draw (0.25 + 0.3 s). Fire is blocked until it ends.
- **Recoil:** stays procedural, through the camera kick spring (Task 5).

- [ ] **Step 1: Failing tests:**
  - `blows_are_seeded_and_bounded`.
  - `perfect_window`.
  - `hitstop_scales_and_caps`.
  - `magazines_follow_real_capacities`: pistol 15, assault rifle 30; others taken from the weapon's real design, documented inline.
  - `empty_magazine_blocks_fire` (pure helper `can_fire(rounds, cycle_left, swapping) -> bool`).
- [ ] **Step 2:** Run. Expected: compile failure.
- [ ] **Step 3:** Implement. Replace `strike`'s continuous drain with blows.
- [ ] **Step 4:** All tests and gates pass.
- [ ] **Step 5:** Commit `feat(combat): telegraphed blows, dodges that matter, a melee combo, magazines`.

### Task 5: Runtime fluidity layer

**Files:**
- Create: `crates/universe-client/src/character/inertia.rs`, `crates/universe-client/src/character/spring.rs`
- Modify: `rig.rs` (an upper-body mask group for fire, reload, holster, draw and melee while running), `crates/universe-client/src/controls.rs` or the camera module (camera roll and kick), `settings.rs` (`acrobatic_camera: Full | Reduced | Off`, default Full, saved in settings)

**Interfaces:**
- `pub fn decay(offset: Quat, half_life: f32, dt: f32) -> Quat`.
- `pub struct Inertia { offsets: Vec<(Entity, Quat, Vec3)> }`, recorded when `Shown.clip` changes, then applied in `PostUpdate` after `AnimationSystems` and before `ik`.
- `pub struct Spring { pub pos: f32, pub vel: f32 }` with `step(target, omega, dt)`, critically damped.
- Half-life 0.1 s; 0.05 s for one-shots.
- The upper mask group is spine_02 and up, the arms and the head. Bone names come from `tools/blender/forge/skeleton.py`.
- LOD 2 *peers* skip inertia and springs. The local survivor always gets the full layer.
- First-person camera during a move with `camera_roll` ≠ 0: pitch/roll += turns × 2π × an ease of elapsed/duration, scaled by the setting (1, 0.35, 0).

- [ ] **Step 1: Failing tests:**
  - `decay_halves_at_half_life`.
  - `decay_reaches_identity`.
  - `spring_settles_without_overshoot`.
  - `camera_roll_completes_a_turn` (pure `camera_roll(spec, elapsed, setting) -> [f32; 2]`).
  - `reduced_setting_scales`.
- [ ] **Step 2:** Run. Expected: compile failure.
- [ ] **Step 3:** Implement. Check the exact Bevy 0.20 mask API in `~/.cargo/registry/src/*/bevy_animation-0.20.1/src/graph.rs` (`add_clip_with_mask`, `add_target_to_mask_group`, `AnimationTargetId`).
- [ ] **Step 4:** All tests and gates pass. Live smoke test: one screenshot mid-roll in third person.
- [ ] **Step 5:** Commit `feat(animation): inertial transitions, upper-body layer, springs, acrobatic camera`.

### Task 6: Forge clips

**Files:**
- Modify: `tools/blender/forge/motion/{kit,posture,air,combat,parkour}.py`, plus `motion/__init__.py` (new families if needed), `tools/blender/forge/checks.py`, `assets/specs/survivor.toml`
- Rebuild: `assets/models/survivor.glb` and its `.contentid` via `nix run .#forge`

**Kit helpers:**
- `anticipate(curve, frames=3, amount)`;
- `overshoot(curve, amount, settle_frames)`;
- `arc(start, end, lift)`;
- `ease(kind)`, covering in/out/inOut cubic and back.

**New checks:**
- `foot_slide(action) ≤ 0.02 m` during contact;
- `abs(duration - moves.toml) ≤ 1/30 s`;
- root displacement within 5 % of `distance` (for moves with distance > 0).

- [ ] **Step 1:** Add the checks first, plus a test entry in the forge test runner (if one exists; otherwise `checks.py` runs at build and fails the build). Expected: the build fails, listing the 21 missing clips.
- [ ] **Step 2:** Author the clips family by family:
  - dodges and roll;
  - flips;
  - land_roll and vault;
  - melee 1–3 and heavy;
  - reload, holster and draw;
  - stagger, knockdown and get_up;
  - die_back;
  - polish the 12 existing clips.
- [ ] **Step 3:** `nix run .#forge`. Expected: the build passes every check and `survivor.glb` holds 43 clips. Read the log line "survivor: 43 clips in the animation graph" at game start.
- [ ] **Step 4:** Live: third-person screenshots at mid-move for roll, flip_front, flip_back, melee_3 and knockdown. Read each and check the silhouette is readable at Low.
- [ ] **Step 5:** Commit `feat(forge): acrobatics, combat and reaction clips`.

### Task 7: Peers see moves

**Files:**
- Modify: `crates/universe-net/src/protocol.rs` (`Pose` gains `act: u8`, `act_t: u16`), `universe_core` (`PROTOCOL_VERSION` += 1), `network.rs` (send), `peers.rs` (receive and drive)

**Rules:**
- The sender sets `act` = the current move's `act()`, or 0, and `act_t` = elapsed in ms.
- The receiver sets `BodyState.act` from `from_act`. An unknown id is treated as none. The receiver advances `act_t` locally between packets.

- [ ] **Step 1: Failing tests:**
  - `pose_round_trips_with_act` (protocol);
  - `unknown_act_is_ignored` (peers helper `act_of(u8) -> Option<MoveId>`).
- [ ] **Step 2:** Run. Expected: compile failure.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** All tests and gates pass.
- [ ] **Step 5:** Commit `feat(net): peers see each other's moves`.

### Task 8: Live acceptance

- [ ] **Step 1:** Release build, then:
  `--sandbox --third-person --quality low --perf --screenshot-after 4` on a test world named `zz-moves`, plus 4 survivors. If there is no bot flag, use one local player and note the gap as a ruling.
  Expected: fps ≥ 30 in the perf overlay. Record the number.
- [ ] **Step 2:** Survival copy test world: only the basics work. A flip input jumps plainly. After 20 sprint jumps the news says "Remembered: Flips".
- [ ] **Step 3:** Delete the test worlds. Ledger. Final whole-branch review.
