//! Saved worlds: one directory per world under the data directory.
//!
//! ```text
//! $XDG_DATA_HOME/universe/worlds/<slug>/world.toml   seed, player, inventory, lexicon
//! $XDG_DATA_HOME/universe/worlds/<slug>/edits.bin    voxel edits (binary, checksummed)
//! ```
//!
//! Files are written to a temporary name and renamed, so a crash mid-save
//! never leaves a half-written world.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use universe_procgen::edits::Edits;

/// Everything about a world that is not regenerated from its seed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldState {
    pub name: String,
    pub seed: u64,
    /// Seconds since the Unix epoch of the last save.
    pub saved_at: u64,
    pub player: PlayerState,
    /// Resources, items and hotbar.
    #[serde(default)]
    pub inventory: crate::inventory::SavedInventory,
    /// `(language, concept, times heard)`.
    pub lexicon: Vec<(u64, u8, u32)>,
    /// Factions, standing, credits and the chronicle.
    #[serde(default)]
    pub society: Option<universe_procgen::society::Society>,
    /// Ships and other belongings.
    #[serde(default)]
    pub possessions: crate::ships::Possessions,
    /// Seed of the star system's home world; `None` means this world's own.
    #[serde(default)]
    pub system: Option<u64>,
    /// Just arrived by ship: spawn fresh instead of at the saved spot.
    #[serde(default)]
    pub arrival: bool,
    /// Credits brought from another world, applied on arrival.
    #[serde(default)]
    pub credits_in: Option<f32>,
    /// What the survivor has recovered; `None` is a world from before amnesia.
    #[serde(default)]
    pub knowledge: Option<universe_procgen::knowledge::Mind>,
    #[serde(default)]
    pub helmet: crate::knowledge::Helmet,
    /// A wrist computer is worn.
    #[serde(default)]
    pub wrist: bool,
    /// The ship this survivor crashed in, until it is repaired.
    #[serde(default)]
    pub wreck: Option<crate::wreck::SavedWreck>,
    /// Who else is left here; `None` for worlds from before scenarios
    /// (everything on), or a planet not yet visited.
    #[serde(default)]
    pub scenario: Option<universe_procgen::scenario::Scenario>,
    /// World generation: 1 intact cities (older saves), 2 ruins.
    #[serde(default = "first_generation")]
    pub generation: u8,
}

fn first_generation() -> u8 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub energy: f32,
    #[serde(default = "full")]
    pub food: f32,
    #[serde(default = "full")]
    pub water: f32,
}

fn full() -> f32 {
    100.0
}

/// Why a world could not be loaded or saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: {1}")]
    Toml(PathBuf, String),
    #[error("{0}: {1}")]
    Edits(PathBuf, universe_procgen::edits::DecodeError),
}

/// Directory holding every saved world.
#[must_use]
pub fn worlds_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("universe").join("worlds"))
}

/// A safe directory name for a world: lowercase ASCII, digits and dashes.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() { "world".into() } else { out }
}

const STATE: &str = "world.toml";
const EDITS: &str = "edits.bin";

/// Writes `bytes` to `path` through a temporary file and a rename.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SaveError> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| SaveError::Io(path.to_owned(), e))
}

/// Writes a world's state and edits into `dir/<slug>/`.
pub fn save(dir: &Path, state: &WorldState, edits: &Edits) -> Result<PathBuf, SaveError> {
    let world = dir.join(slug(&state.name));
    std::fs::create_dir_all(&world).map_err(|e| SaveError::Io(world.clone(), e))?;
    let text =
        toml::to_string(state).map_err(|e| SaveError::Toml(world.join(STATE), e.to_string()))?;
    write_atomic(&world.join(EDITS), &edits.to_bytes())?;
    write_atomic(&world.join(STATE), text.as_bytes())?;
    Ok(world)
}

/// Reads a world saved by [`save`]; a missing `edits.bin` means no edits.
pub fn load(world: &Path) -> Result<(WorldState, Edits), SaveError> {
    let state = read_state(world)?;
    let path = world.join(EDITS);
    let edits = match std::fs::read(&path) {
        Ok(bytes) => Edits::from_bytes(&bytes).map_err(|e| SaveError::Edits(path, e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Edits::default(),
        Err(e) => return Err(SaveError::Io(path, e)),
    };
    Ok((state, edits))
}

fn read_state(world: &Path) -> Result<WorldState, SaveError> {
    let path = world.join(STATE);
    let text = std::fs::read_to_string(&path).map_err(|e| SaveError::Io(path.clone(), e))?;
    toml::from_str(&text).map_err(|e| SaveError::Toml(path, e.to_string()))
}

/// Every readable world in `dir`, most recently saved first.
#[must_use]
pub fn list(dir: &Path) -> Vec<(PathBuf, WorldState)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut worlds: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter_map(|p| read_state(&p).ok().map(|s| (p, s)))
        .collect();
    worlds.sort_by_key(|(_, s)| std::cmp::Reverse(s.saved_at));
    worlds
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use universe_procgen::voxel::Voxel;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("universe-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    pub(crate) fn state(name: &str, saved_at: u64) -> WorldState {
        WorldState {
            name: name.into(),
            seed: 42,
            saved_at,
            player: PlayerState {
                pos: [1.5, 20.0, -3.25],
                yaw: 0.5,
                pitch: -0.1,
                health: 80.0,
                energy: 55.5,
                food: 100.0,
                water: 100.0,
            },
            inventory: crate::inventory::SavedInventory {
                resources: vec![("iron".into(), 2.5)],
                items: vec![("tool:pickaxe".into(), 1)],
                hotbar: vec!["tool:pickaxe".into()],
            },
            lexicon: vec![(42, 0, 3), (42, 5, 1)],
            possessions: crate::ships::Possessions::default(),
            system: None,
            arrival: false,
            credits_in: None,
            knowledge: None,
            helmet: crate::knowledge::Helmet::Intact,
            generation: 1,
            wrist: false,
            wreck: None,
            scenario: None,
            society: Some(universe_procgen::society::Society::generate(
                universe_core::Seed(1),
                &["Ix".into(), "Vash".into()],
            )),
        }
    }

    #[test]
    fn old_saves_are_legacy() {
        let mut table: toml::Table =
            toml::from_str(&toml::to_string(&state("old", 1)).unwrap()).unwrap();
        table.remove("knowledge");
        table.remove("helmet");
        table.remove("wrist");
        table.remove("wreck");
        table.remove("scenario");
        let old: WorldState = toml::from_str(&toml::to_string(&table).unwrap()).unwrap();
        assert_eq!(old.knowledge, None);
        assert_eq!(old.helmet, crate::knowledge::Helmet::Intact);
        assert_eq!(old.generation, 1, "old worlds keep intact cities");
        assert!(!old.wrist);
        assert_eq!(old.wreck, None, "old worlds have no wreck");
        assert_eq!(old.scenario, None, "old worlds have no scenario switches");
    }

    #[test]
    fn minds_round_trip() {
        let dir = scratch("minds");
        let mut s = state("amnesiac", 1);
        s.knowledge = Some(universe_procgen::knowledge::Mind::starting(
            universe_procgen::knowledge::Graph::embedded(),
            universe_core::Seed(9),
        ));
        s.knowledge
            .as_mut()
            .unwrap()
            .notes
            .insert("ceramics".into(), 4);
        s.helmet = crate::knowledge::Helmet::Cracked;
        let path = save(&dir, &s, &Edits::default()).unwrap();
        let (back, _) = load(&path).unwrap();
        assert_eq!(back.knowledge, s.knowledge);
        assert_eq!(back.helmet, crate::knowledge::Helmet::Cracked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slugs_are_filesystem_safe() {
        assert_eq!(slug("My World!"), "my-world");
        assert_eq!(slug("  Neo  Tokyo 2099 "), "neo-tokyo-2099");
        assert_eq!(slug("../../etc/passwd"), "etc-passwd");
        assert_eq!(slug("???"), "world");
    }

    #[test]
    fn worlds_round_trip() {
        let dir = scratch("round-trip");
        let mut edits = Edits::default();
        edits.set([5, 6, 7], Voxel::NEON);
        let path = save(&dir, &state("Neon Home", 10), &edits).unwrap();
        assert_eq!(path, dir.join("neon-home"));
        let (loaded, loaded_edits) = load(&path).unwrap();
        assert_eq!(loaded, state("Neon Home", 10));
        assert_eq!(loaded_edits, edits);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_twice_overwrites_cleanly() {
        let dir = scratch("overwrite");
        save(&dir, &state("a", 1), &Edits::default()).unwrap();
        let path = save(&dir, &state("a", 2), &Edits::default()).unwrap();
        assert_eq!(load(&path).unwrap().0.saved_at, 2);
        let leftovers: Vec<_> = std::fs::read_dir(&path)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporary files left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn listing_is_newest_first_and_skips_junk() {
        let dir = scratch("list");
        save(&dir, &state("old", 100), &Edits::default()).unwrap();
        save(&dir, &state("new", 200), &Edits::default()).unwrap();
        std::fs::create_dir_all(dir.join("broken")).unwrap();
        std::fs::write(dir.join("broken/world.toml"), "seed = \"not a number\"").unwrap();
        let names: Vec<String> = list(&dir).into_iter().map(|(_, s)| s.name).collect();
        assert_eq!(names, ["new", "old"]);
        assert!(list(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_edits_mean_an_untouched_world() {
        let dir = scratch("no-edits");
        let path = save(&dir, &state("w", 1), &Edits::default()).unwrap();
        std::fs::remove_file(path.join("edits.bin")).unwrap();
        assert_eq!(load(&path).unwrap().1, Edits::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
