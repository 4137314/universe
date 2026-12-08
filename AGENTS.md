# Agent operating contract for Universe

- Work inside `nix develop`; the toolchain is pinned in `rust-toolchain.toml`.
- Generation must stay deterministic and platform-independent: derive from
  `universe_core::Seed`, never from thread RNGs, time or float hashing.
- Engine-free logic belongs in `universe-procgen`/`universe-economy`/`universe-core`
  with unit tests; Bevy code stays in `universe-render`/`universe-client`.
- Every performance cost goes through `universe_render::Quality` presets; the
  `low` preset must stay playable on an Intel UHD 620 (ThinkPad T480).
- Never commit wallet keys, mnemonics, `economy.toml` or `.env` files; never
  hard-code wallet addresses.
- Before reporting done: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo nextest run --workspace`.
- Conventional commits; never push without the maintainer's request.
