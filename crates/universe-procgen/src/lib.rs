//! Parametric content generation.
//!
//! This crate is renderer-agnostic: it produces plain data (voxels, colours,
//! mesh buffers) from a [`Seed`](universe_core::Seed) and parameters, so it can
//! be unit-tested, run headless on peers, and reused by any front end.

pub mod anim;
pub mod artefact;
pub mod astro;
pub mod ballistics;
pub mod biome;
pub mod city;
pub mod craft;
pub mod crash;
pub mod creature;
pub mod edits;
pub mod gltf;
pub mod hud;
pub mod knowledge;
pub mod language;
pub mod matter;
pub mod memory;
pub mod mesh;
pub mod moves;
pub mod noise;
pub mod palette;
pub mod parkour;
pub mod physics;
pub mod scenario;
pub mod smooth;
pub mod society;
pub mod sound;
pub mod texture;
pub mod voxel;
pub mod wreck;
