# Architecture

## Principles

1. **Determinism first.** All content comes from `Seed` + parameters through
   integer-defined algorithms (`universe-core`). Two peers with the same seed
   generate identical worlds, so the network carries only seeds, edits and
   events, never meshes or textures.
2. **Engine at the edge.** Generation and rules (`procgen`, `economy`) are plain
   Rust with unit tests; Bevy is used only in `render` and `client`.
3. **Budget by preset.** Every cost (canvas size, view radius, shadows, jobs
   per frame) is a field of `Quality`, so low-end and high-end machines run the
   same code paths with different numbers.

## Rendering

```
WorldCamera (Camera3d) ──renders──▶ canvas Image (window / N pixels)
                                          │ Sprite, nearest filtering
OuterCamera (Camera2d) ──renders──▶ window, scale 1/N
```

`N` is the integer closest to `window_height / preset.canvas_height()`, so
pixels stay square and crisp at any window size. The canvas is resized on
window or preset changes.

Voxel chunks (32³) are generated and meshed on the async compute pool and
streamed around the camera; colours come from a seeded palette with pixel-art
hue shifting (cool shadows, warm highlights) baked into vertex colours, so
chunks share one material and batch well.

Planned: outline/posterise post-process, per-vertex AO, greedy meshing, LOD
for distant chunks, GPU-instanced parametric props and creatures.

## Networking

`universe-net` runs a libp2p swarm (QUIC + TCP/noise/yamux, gossipsub,
identify, optional mDNS) on a dedicated thread with a Tokio runtime. The game
sends `NetCommand`s and drains `NetEvent`s once per frame; it never blocks on
I/O. Offline play never starts the thread.

mDNS (LAN discovery) dials only private or link-local addresses, by peer id. Gossipsub peer scoring is on; no peer is made explicit, so none bypasses scoring.

Planned: persistent peer identity, connection limits, Kademlia DHT for world/region discovery,
relay + DCUtR for NAT traversal, signed edit logs (CRDT) per region.

## Parametric systems (planned)

- **Knowledge graph:** technologies, spells and language fragments are nodes
  generated per universe; discovering one unlocks crafting parameters.
- **Alien languages:** per-species phonology, grammar and lexicon derived from
  the seed; text is shown in glyphs and progressively translated as the player
  learns fragments.
- **Engineering:** weapons and vehicles are assembled from parametric parts
  whose stats follow from geometry and materials.
