# Contributing

1. `nix develop` (or Rust 1.97.1 plus Bevy's native dependencies).
2. Keep generation deterministic: no `rand` thread RNG, no floats in seeds or
   hashes; derive everything from `universe_core::Seed`.
3. Keep engine-free logic out of `universe-render`/`universe-client` so it can
   be tested without a GPU.
4. Before pushing: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo nextest run --workspace`, `taplo fmt --check`, `typos`.
5. Conventional commit messages (`feat:`, `fix:`, `docs:`...), small focused PRs.

Contributions are licensed under MIT OR Apache-2.0.
