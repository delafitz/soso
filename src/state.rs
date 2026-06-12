//! Persistent "last login" state.
//!
//! The greeter user usually can't read the system login logs (wtmp/lastlog), so
//! soso keeps its own small record: who logged in last, and when. It's written
//! on each successful login and read back on the next start to pre-fill the
//! username and show a "Last login" line.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Username from the most recent successful login.
    pub last_user: String,
    /// Human-readable local time of that login (formatted at write time, so no
    /// parsing is needed to display it again).
    pub last_login: String,
}

impl State {
    /// Read the state file. Returns the default (empty) state if it's missing or
    /// unreadable — a first run simply has no previous login to show.
    pub fn load(path: &Path) -> State {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_default(),
            Err(_) => State::default(),
        }
    }

    /// Record a successful login. Best-effort: failures are logged but never
    /// block the login, since the session matters more than the bookkeeping.
    pub fn save(path: &Path, user: &str, login_time: &str) {
        let state = State {
            last_user: user.to_string(),
            last_login: login_time.to_string(),
        };
        let text = match toml::to_string(&state) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("soso: could not serialize state: {e}");
                return;
            }
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, text) {
            eprintln!("soso: could not write state {}: {e}", path.display());
        }
    }
}

/// Current local time, formatted for display and for storing in the state file.
pub fn now_display() -> String {
    chrono::Local::now().format("%a %Y-%m-%d %H:%M").to_string()
}
