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
- **Parametric everything.** Every asset derives deterministically from a seed
  and parameters (`universe-procgen`), so peers regenerate the world locally
  and only exchange seeds and edits.
- **Planets and biomes.** Every seed is a planet (temperate, desert, frozen,
  volcanic, jungle, crystalline) with its own gravity, haze and biomes: sand,
  snow and ice lakes, basalt with lava, bioluminescent jungles with trees,
  crystal fields, and neon cyberpunk cities.
- **Survive and build.** Mine and place voxels, manage health and suit energy,
  avoid lava and long falls.
- **Aliens with real languages.** Each species has a body plan and a generated
  language; words become readable as you hear them, so you decipher them by
  listening.
- **Power-user UI.** A vim-style settings console (`:` or `F10`), a frame-time
  overlay and benchmark mode (`--exit-after` prints avg FPS and p99).
- **Offline or online.** Single-player needs no network. `--online` joins the
  libp2p network (QUIC/TCP, gossipsub, mDNS on the LAN, explicit `--peer`s).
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
| `--online`, `--peer <multiaddr>` | join the p2p network |
| `--save-settings` | write the effective settings to `~/.config/universe/settings.toml` |
| `--screenshot-after <s>`, `--exit-after <s>` | scripted screenshots; `--exit-after` also prints a frame-time summary |

In game:

| Keys | Action |
|------|--------|
| click / `Esc` | capture / release the mouse |
| `WASD`, `Space`, `Shift` | walk, jump, sprint (uses suit energy) |
| `LMB` / `RMB` | mine / place the selected block |
| `1`-`9`, mouse wheel | select a hotbar slot |
| `E` | talk to the alien under the crosshair |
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
| `universe-procgen` | noise, hue-shifted palettes, voxel terrain, meshing (no engine dependency) |
| `universe-render` | Bevy plugins: pixel canvas, quality presets, chunk streaming |
| `universe-net` | libp2p node on its own thread, polled by the game loop |
| `universe-economy` | tradeable asset kinds and the developer-fee split |
| `universe-client` | the `universe` binary |

See [docs/architecture.md](docs/architecture.md).

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). CI runs fmt, clippy (pedantic, `-D
warnings`), tests on Linux/Windows/macOS, docs, `cargo deny`, `nix flake check`
and a secret scan.

## License

Code is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE),
at your option.
