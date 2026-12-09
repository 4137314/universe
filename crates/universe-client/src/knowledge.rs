//! The survivor's recovered knowledge and the state of their helmet.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use universe_procgen::knowledge::Mind;

/// What this survivor knows; legacy (everything) unless a fresh world says otherwise.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Memory(pub Mind);

/// The helmet's HUD hardware.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Helmet {
    /// Worlds from before the crash: the full HUD.
    #[default]
    Intact,
    /// After the crash: no compass, no status line.
    Cracked,
}

/// A brand-new world whose survivor has not woken yet; holds the world seed.
#[derive(Resource, Debug, Clone, Copy)]
pub struct CrashStart(pub u64);

#[derive(Debug, Default)]
pub struct KnowledgePlugin;

impl Plugin for KnowledgePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Memory>().init_resource::<Helmet>();
    }
}
