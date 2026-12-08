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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub seed: u64,
    pub quality: Quality,
    pub fullscreen: bool,
    pub vsync: bool,
    pub online: bool,
    pub peers: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 0x5EED_0F01_2345_6789,
            quality: Quality::default(),
            fullscreen: false,
            vsync: true,
            online: false,
            peers: Vec::new(),
        }
    }
}

impl Settings {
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
    fn settings_round_trip() {
        let s = Settings::default();
        assert_eq!(
            toml::from_str::<Settings>(&toml::to_string(&s).unwrap()).unwrap(),
            s
        );
    }
}
