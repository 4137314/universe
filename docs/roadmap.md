# Roadmap

## 0.1: Scaffold (current)

- [x] Cargo workspace, Nix flake, pinned toolchain
- [x] Pixel canvas with integer upscaling and quality presets
- [x] Seeded terrain, palettes, chunk streaming
- [x] libp2p node (QUIC/TCP, gossipsub, mDNS), offline by default
- [x] Fee schedule with exact settlement
- [x] CI on Linux/Windows/macOS, release builds, `nix flake check`

## 0.2: Looks

- Outline and posterise post-process, per-vertex AO, greedy meshing
- Day/night cycle, seeded skies and atmospheres
- Distant-chunk LOD; benchmark scene and frame-time budget per preset (T480 target: 60 fps on `low`)

## 0.3: Play

- Player controller, collision, digging and placing voxels
- Inventory, crafting, survival stats
- Parametric weapons and first combat

## 0.4: Together

- Persistent identity, DHT, NAT traversal
- Region edit logs (CRDT) replicated over gossipsub

## 0.5: Universe

- Multiple planets and space travel, parametric vehicles
- Knowledge graph, alien species and languages, magic

## 0.6: Economy (testnet)

- Chain selection, marketplace contract with enforced fee, asset hash commitments
- External wallet signing; legal review before any mainnet
