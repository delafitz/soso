//! Configuration loaded from a TOML file (defaults are used when absent).

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Where we look for the config when no `--config` argument is given.
pub const DEFAULT_CONFIG_PATH: &str = "/etc/greetd/soso.toml";

/// Stylesheet auto-loaded (if it exists) when no `--style` argument is given.
/// Layered on top of the baked-in baseline, so it only needs to override.
pub const DEFAULT_STYLE_PATH: &str = "/etc/greetd/soso.css";

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Path to the background image shown behind the login card.
    pub background: PathBuf,
    /// Gaussian blur radius (px) applied to the background. 0 disables it.
    pub background_blur: f64,
    /// Command (argv) launched as the user's session after a successful login.
    pub session_command: Vec<String>,
    /// Username to pre-fill in the login field. When empty, soso falls back to
    /// the user recorded from the last successful login (see `state_file`).
    pub default_user: String,
    /// Where soso records the last successful login (user + time). Must be
    /// writable by the user the greeter runs as.
    pub state_file: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            background: PathBuf::from("/usr/share/backgrounds/nord.jpg"),
            background_blur: 16.0,
            session_command: vec!["niri-session".to_string()],
            default_user: String::new(),
            state_file: PathBuf::from("/var/cache/soso/state.toml"),
        }
    }
}

impl Config {
    /// Load config from `path`, falling back to defaults if it cannot be read
    /// or parsed. A greeter must never fail to start over a bad config, so we
    /// log the problem and carry on with sane defaults.
    pub fn load(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(config) => config,
                Err(err) => {
                    eprintln!("soso: failed to parse {}: {err}; using defaults", path.display());
                    Config::default()
                }
            },
            Err(err) => {
                eprintln!("soso: could not read {}: {err}; using defaults", path.display());
                Config::default()
            }
        }
    }
}
