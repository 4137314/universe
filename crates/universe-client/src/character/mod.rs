//! The survivor: the one character everyone plays, built by Blender
//! (`tools/blender/forge`) and animated here.

pub mod clips;
pub mod ik;
pub mod rig;

pub use rig::{Survivor, SurvivorAssets, SurvivorPlugin, spawn_survivor};
