//! Start-up settings: a TOML file, overridden by command-line flags.

use std::path::PathBuf;

use clap::Parser;
use serde::{Deserialize, Serialize};
use universe_render::Quality;

/// Universe: an open source p2p parametric pixel-art sandbox.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    /// Settings file (default: `$XDG_CONFIG_HOME/universe/settings.toml`).
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// World seed; every planet, palette and language derives from it.
    #[arg(long)]
    pub seed: Option<u64>,
    /// Rendering preset (low suits integrated GPUs such as Intel UHD 620).
    #[arg(long, value_enum)]
    pub quality: Option<Quality>,
    /// Start in borderless fullscreen.
    #[arg(long)]
    pub fullscreen: bool,
    /// Window size in physical pixels, e.g. `1280x720`.
    #[arg(long, value_parser = parse_window)]
    pub window: Option<[u32; 2]>,
    /// Disable vertical sync (uncapped frame rate, for benchmarking).
    #[arg(long)]
    pub no_vsync: bool,
    /// Join the peer-to-peer network (default is offline).
    #[arg(long)]
    pub online: bool,
    /// Peer multiaddr to dial at start-up; repeatable.
    #[arg(long = "peer")]
    pub peers: Vec<String>,
    /// Write the effective settings to the settings file and exit.
    #[arg(long)]
    pub save_settings: bool,
    /// Save a screenshot after this many seconds (benchmarks, smoke tests).
    #[arg(long, value_name = "SECONDS")]
    pub screenshot_after: Option<f32>,
    /// Quit after this many seconds (benchmarks, smoke tests).
    #[arg(long, value_name = "SECONDS")]
    pub exit_after: Option<f32>,
    /// Start in third person (toggle with F5).
    #[arg(long)]
    pub third_person: bool,
    /// Play this saved world (created if missing), skipping the menu.
    #[arg(long, value_name = "NAME")]
    pub world: Option<String>,
    /// Start at this column instead of the spawn street (screenshots, benchmarks).
    #[arg(long, value_name = "X,Z", value_parser = parse_at, allow_hyphen_values = true)]
    pub at: Option<[i32; 2]>,
    /// Test kit: every weapon, ammo, tools, stations and all knowledge. Without
    /// `--world` the world is throwaway and never saved.
    #[arg(long)]
    pub sandbox: bool,
    /// Start with the settings console open (UI smoke tests).
    #[arg(long, hide = true)]
    pub open_settings: bool,
}

/// Parses `WIDTHxHEIGHT` (both non-zero).
impl Cli {
    /// Whether to go straight into a world instead of the start menu.
    #[must_use]
    pub fn skips_menu(&self) -> bool {
        self.seed.is_some()
            || self.world.is_some()
            || self.screenshot_after.is_some()
            || self.exit_after.is_some()
            || self.sandbox
    }
}

pub fn parse_window(s: &str) -> Result<[u32; 2], String> {
    let (w, h) = s
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("expected WIDTHxHEIGHT, got {s:?}"))?;
    let dim = |v: &str| match v.trim().parse::<u32>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("invalid dimension {v:?} in {s:?}")),
    };
    Ok([dim(w)?, dim(h)?])
}

/// Parses `X,Z` world coordinates.
pub fn parse_at(s: &str) -> Result<[i32; 2], String> {
    let (x, z) = s
        .split_once(',')
        .ok_or_else(|| format!("expected X,Z, got {s:?}"))?;
    let coord = |v: &str| {
        v.trim()
            .parse::<i32>()
            .map_err(|_| format!("invalid coordinate {v:?} in {s:?}"))
    };
    Ok([coord(x)?, coord(z)?])
}

#[derive(bevy::prelude::Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub seed: u64,
    pub quality: Quality,
    pub fullscreen: bool,
    /// Window size in physical pixels; the platform decides when absent.
    pub window: Option<[u32; 2]>,
    pub vsync: bool,
    pub online: bool,
    pub peers: Vec<String>,
    /// Vertical field of view, degrees.
    pub fov: f32,
    /// Mouse-look multiplier.
    pub sensitivity: f32,
    /// Master volume, `0..=1`.
    pub volume: f32,
    /// Show the frame-time overlay at start.
    pub perf: bool,
    /// Rebound controls, `action = "key"` (see `keymap`); unset ones keep defaults.
    pub keys: std::collections::BTreeMap<String, String>,
    /// How much the first-person camera turns with rolls and flips.
    pub acrobatic_camera: AcrobaticCamera,
}

/// How much the first-person camera follows the body through rolls and
/// flips: all the way, a little (less motion sickness), or not at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AcrobaticCamera {
    #[default]
    Full,
    Reduced,
    Off,
}

impl AcrobaticCamera {
    /// Fraction of the body's turn the camera follows.
    #[must_use]
    pub fn scale(self) -> f32 {
        match self {
            AcrobaticCamera::Full => 1.0,
            AcrobaticCamera::Reduced => 0.35,
            AcrobaticCamera::Off => 0.0,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 0x5EED_0F01_2345_6789,
            quality: Quality::default(),
            fullscreen: false,
            window: None,
            vsync: true,
            online: false,
            peers: Vec::new(),
            fov: 70.0,
            sensitivity: 1.0,
            volume: 0.7,
            perf: false,
            keys: std::collections::BTreeMap::new(),
            acrobatic_camera: AcrobaticCamera::default(),
        }
    }
}

impl Settings {
    /// Writes the settings as TOML to `path` (or the default path); returns it.
    pub fn save(&self, path: Option<PathBuf>) -> Result<PathBuf, String> {
        let path = path
            .or_else(Self::default_path)
            .ok_or("no settings path (set --config or HOME)")?;
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("universe").join("settings.toml"))
    }

    /// Loads the file if present, then applies command-line overrides.
    pub fn resolve(cli: &Cli) -> Result<Self, String> {
        let path = cli.config.clone().or_else(Self::default_path);
        let mut s = match path.as_deref().filter(|p| p.exists()) {
            Some(p) => {
                let text =
                    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
                toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?
            }
            None => Settings::default(),
        };
        s.apply(cli);
        Ok(s)
    }

    fn apply(&mut self, cli: &Cli) {
        if let Some(seed) = cli.seed {
            self.seed = seed;
        }
        if let Some(q) = cli.quality {
            self.quality = q;
        }
        self.fullscreen |= cli.fullscreen;
        if cli.window.is_some() {
            self.window = cli.window;
        }
        self.vsync &= !cli.no_vsync;
        self.online |= cli.online || !cli.peers.is_empty();
        self.peers.extend(cli.peers.iter().cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_overrides_file() {
        let cli = Cli::parse_from([
            "universe",
            "--seed",
            "7",
            "--quality",
            "low",
            "--peer",
            "/ip4/1.2.3.4/tcp/1",
        ]);
        let mut s: Settings =
            toml::from_str("seed = 3\nquality = \"ultra\"\nvsync = true").unwrap();
        s.apply(&cli);
        assert_eq!(s.seed, 7);
        assert_eq!(s.quality, Quality::Low);
        assert!(s.online, "a peer implies online");
        assert!(s.vsync);
    }

    #[test]
    fn parses_window_sizes() {
        assert_eq!(parse_window("1280x720"), Ok([1280, 720]));
        assert_eq!(parse_window("640X360"), Ok([640, 360]));
        assert!(parse_window("0x720").is_err());
        assert!(parse_window("wide").is_err());
        assert!(parse_window("1280x").is_err());
        assert_eq!(parse_at("120,-40"), Ok([120, -40]));
        assert_eq!(parse_at(" -5 , 7 "), Ok([-5, 7]));
        assert!(parse_at("5").is_err());
        assert!(parse_at("a,b").is_err());
    }

    #[test]
    fn old_files_with_a_skin_still_load() {
        let s: Settings = toml::from_str("skin = 3\nfov = 80.0").unwrap();
        assert!((s.fov - 80.0).abs() < f32::EPSILON);
        assert!(
            !toml::to_string(&s).unwrap().contains("skin"),
            "everyone plays the survivor"
        );
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings::default();
        assert_eq!(
            toml::from_str::<Settings>(&toml::to_string(&s).unwrap()).unwrap(),
            s
        );
    }
}
