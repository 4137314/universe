# Roadmap

## 0.1: Scaffold

- [x] Cargo workspace, Nix flake, pinned toolchain
- [x] Pixel canvas with integer upscaling and quality presets
- [x] Seeded terrain, palettes, chunk streaming
- [x] libp2p node (QUIC/TCP, gossipsub, mDNS), offline by default
- [x] Fee schedule with exact settlement
- [x] CI on Linux/Windows/macOS, release builds, `nix flake check`

## 0.2: Looks

- [x] Parametric PBR texture atlas (panels, concrete, wet asphalt, lit glass, neon)
- [x] Seeded cyberpunk districts: street grid, towers, neon bands and lane markers
- [x] HDR night lighting, tonemapping, bloom (medium+), SSAO (high+), tinted fog
- [x] First-person player with gravity and voxel collision; noclip only on `F2`
- [x] Planet kinds and biomes (sand, snow, ice, basalt and lava, jungle, crystal fields)
- [x] Faces hidden by neighbouring chunks are culled; benchmark summary on `--exit-after`
- [ ] Per-voxel window variation, outline post-process, greedy meshing
- [ ] Distant-chunk LOD; frame-time budget per preset (T480 target: 60 fps on `low`)

## 0.3: Play (current)

- [x] Mining and placing voxels, 9-slot inventory
- [x] Health and suit energy, fall and lava damage, respawn
- [x] HUD: crosshair, vitals, compass, biome, hotbar
- [x] Vim-style settings console persisted to `settings.toml`
- [x] Player suits from a skin seed, third person
- [x] Alien species with body plans and decipherable generated languages
- [ ] Saving edits to disk; crafting
- [ ] Parametric weapons and first combat

## 0.4: Together

- Persistent identity, DHT, NAT traversal
- Region edit logs (CRDT) replicated over gossipsub

## 0.5: Universe

- Multiple planets and space travel, parametric vehicles
- Knowledge graph, magic

## 0.6: Economy (testnet)

- Chain selection, marketplace contract with enforced fee, asset hash commitments
- External wallet signing; legal review before any mainnet
