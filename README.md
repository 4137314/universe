# Universe

An open source, peer-to-peer, pixel-art 3D sandbox: survival, voxel building,
planet exploration and fast combat, where **everything is generated from
parameters**: terrain, palettes, creatures, alien languages, lore, magic and
technology.

> Status: 0.2 in progress. Walk a seeded cyberpunk city at night (textured
> voxels, neon, bloom) over the p2p layer; gameplay systems are on the
> [roadmap](docs/roadmap.md).

## Highlights

- **Pixel-art 3D that scales.** The world renders into a low-resolution canvas
  that is upscaled at an integer factor with nearest-neighbour filtering. GPU
  cost follows the canvas, not the window, so the same build runs on an Intel
  UHD 620 laptop (`--quality low`) and on a modern gaming GPU (`--quality ultra`).
  From `high` up, natural ground is drawn as smooth surface-nets terrain at
  native resolution instead of voxel cubes. Every feature is the same on every
  preset.
- **Parametric everything.** Every asset derives deterministically from a seed
  and parameters (`universe-procgen`), so peers regenerate the world locally
  and only exchange seeds and edits.
- **Planets and biomes.** Every seed is a planet (temperate, desert, frozen,
  volcanic, jungle, crystalline) with its own gravity, haze and biomes: sand,
  snow and ice lakes, basalt with lava, bioluminescent jungles with trees,
  crystal fields, and neon cyberpunk cities.
- **One survivor.** Everyone plays the same alien, stranded on a planet after
  the apocalypse. Its body and 22 animations (locomotion blended by speed,
  jump and landings, climb, mantle, slide, vault, aim, fire, flinches,
  death, digging, crafting) are built by Blender, headless and
  deterministically, from `assets/specs/survivor.toml`; feet adapt to the
  voxels underfoot and the upper body follows the camera.
- **Waking with no memory.** A new world starts after a crash, in the wild,
  with a cracked helmet and only survival basics plus a few seeded memories.
  Recipes unlock as you recover a map of real science (fire, metallurgy,
  glass, semiconductors, plasma...) by digging and crafting: `Tab`, then `n`.
  Cities are ruins: hold `E` on a book to study it, dig a device next to a
  workbench to take it apart, and key discoveries bring back memories of the
  accident. The HUD is equipment: the cracked helmet shows vitals and
  thoughts only; a crafted Mk1 helmet adds compass and status, Mk2 a
  spectrometer naming what you look at, and a wrist computer keeps knowledge
  notes, the memories log (`Tab`, `n`, `n`) and reads data drives and
  terminals. Your ship lies wrecked beside you: stand by it, `Tab` and `n`
  to the wreck pane, and repair each component once you know how (machining,
  electric motors, plasma, computing, cultivation) with the materials and a
  workbench or fabricator placed next to it. Repaired, it is yours to fuel and
  fly; nobody sells ships any more. Each new world draws who else is left:
  nobody (the creatures are just animals, and the ruins richer), other
  survivors' factions to trade with, or natives whose language you decipher
  (fewer artefacts left lying about). Worlds saved before this keep everything,
  intact cities and shuttle dealers included.
- **Survive and build.** Mine with real tools (no one-hit breaking), smelt
  and fabricate at workbenches, furnaces and CNC fabricators; eat and drink
  (2500 kcal and 2.5 L a day, more in deserts); avoid lava and long falls.
- **Physical combat and movement.** Slugs fly with quadratic drag in each
  planet's air and gravity; lasers and coilguns spend suit energy; recoil
  follows momentum. Sprint, slide, climb walls and pull up onto ledges.
- **Society and careers.** Factions remember what you do: trade, take jobs,
  hunt bounties or become one. Standing, titles and a running chronicle.
- **Ships and other planets.** Buy a nuclear thermal shuttle from friendly
  factions, refuel it by electrolysing ice, and fly to the other planets of
  the system (real Hohmann delta-v and Tsiolkovsky propellant).
- **Blender pipeline.** `tools/blender/forge` builds the survivor (rig,
  body, LODs, clips) from a spec, byte-identical on every run;
  `universe-export` writes creatures and terrain as deterministic glTF and
  `tools/blender` imports them by seed. See [docs/blender.md](docs/blender.md).
- **Aliens with real languages.** Each species has a body plan and a generated
  language; words become readable as you hear them, so you decipher them by
  listening.
- **Power-user UI.** A vim-style settings console (`:` or `F10`), a frame-time
  overlay and benchmark mode (`--exit-after` prints avg FPS and p99).
- **Offline or online.** Single-player needs no network. `--online` joins the
  libp2p network (QUIC/TCP, gossipsub, mDNS on the LAN, explicit `--peer`s):
  peers see each other's survivors, animated from how they move, and share
  edits and chat.
- **Player-made economy.** Crafted artifacts, blueprints and discovered
  knowledge can be traded for crypto; a symbolic, capped developer fee funds the
  project. Nothing for sale is unobtainable by playing. See
  [docs/economy.md](docs/economy.md).

## Quick start

```sh
nix develop            # pinned toolchain + native deps (or install Rust 1.97.1 and the Bevy deps)
cargo run --release -p universe-client -- --quality low
nix run .              # build and run the packaged game
```

**Non-NixOS hosts** (Arch, Ubuntu...): binaries built in `nix develop` use
Nix's Vulkan loader, which cannot find the host GPU drivers. Append the host
library directory when running, e.g. on Arch:
`LD_LIBRARY_PATH=$LD_LIBRARY_PATH:/usr/lib cargo run -p universe-client`
(or use [nixGL](https://github.com/nix-community/nixGL)). Release archives built
by CI link against the system libraries and need nothing extra.

Useful flags (`universe --help` for all):

| Flag | Effect |
|------|--------|
| `--seed <u64>` | pick the universe |
| `--quality low\|medium\|high\|ultra` | canvas size, view distance, shadows |
| `--fullscreen`, `--no-vsync`, `--window 1280x720` | window mode, uncapped frame rate, size |
| `--third-person` | start with the camera behind the player |
| `--sandbox` | test kit: every weapon (hotbar 1-4), 200 rounds, drill, plasma cutter, stations, food and all knowledge; throwaway world unless `--world` is given |
| `--online`, `--peer <multiaddr>` | join the p2p network |
| `--save-settings` | write the effective settings to `~/.config/universe/settings.toml` |
| `--screenshot-after <s>`, `--exit-after <s>` | scripted screenshots; `--exit-after` also prints a frame-time summary |

In game:

| Keys | Action |
|------|--------|
| click / `Esc` | capture / release the mouse |
| `WASD`, `Space`, `Shift` | walk, jump, sprint (uses suit energy) |
| `Ctrl` while sprinting, hold `Space` at a wall | slide; climb, or pull up onto a ledge |
| `LMB` / `RMB` | mine, or fire the selected weapon / place a block, eat, drink |
| `Tab` | cargo, crafting, standing and possessions (`j`/`k`, `Enter`) |
| `B` | board a parked ship (`j`/`k` destination, `Enter` launch) |
| `1`-`9`, mouse wheel | select a hotbar slot |
| `E` | talk to the alien under the crosshair (`1`-`5`: listen, sell, work, leave, buy a ship) |
| `F5` | first / third person |
| `:` or `F10` | settings console |
| `F1` `F2` `F3` `F4` | help, noclip, frame-time overlay, cycle quality |
| `F11` `F12` | fullscreen, screenshot |

The settings console uses vim keys: `j`/`k` (with counts, `5j`), `gg`/`G`,
`h`/`l` to change a value, `Enter` to toggle, `/` to search and `n`/`N`,
`:set fov=90`, `:set novsync`, `:set perf!`, `:w` to save to
`settings.toml`, `:q` or `Esc` to close, `ZZ` to save and close, `:e!` to
restore the values from when it opened.

## Workspace

| Crate | Role |
|-------|------|
| `universe-core` | seeds and a portable deterministic RNG |
| `universe-procgen` | terrain, meshing, animation, ballistics, astrodynamics, society, glTF (no engine dependency) |
| `universe-render` | Bevy plugins: pixel canvas, quality presets, chunk streaming |
| `universe-net` | libp2p node on its own thread, polled by the game loop |
| `universe-economy` | tradeable asset kinds and the developer-fee split |
| `universe-export` | glTF export of creatures, clips and terrain for Blender |
| `universe-client` | the `universe` binary |

See [docs/architecture.md](docs/architecture.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). CI runs fmt, clippy (pedantic, `-D
warnings`), tests on Linux/Windows/macOS, docs, `cargo deny`, `nix flake check`
and a secret scan.

## License

Code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE),
at your option.
