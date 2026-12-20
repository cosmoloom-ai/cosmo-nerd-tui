//! Where the TUI keeps its own files: `$COSMO_NERD_TUI_HOME`, else
//! `$XDG_CONFIG_HOME/cosmo-nerd-tui`, else `~/.config/cosmo-nerd-tui` (on
//! Windows `%APPDATA%\cosmo-nerd-tui`). Cosmo's own state (sessions,
//! diagrams) stays where the app keeps it: the TUI and the app share it.

use std::path::PathBuf;

/// Overrides the folder (tests, portable setups).
pub const ENV: &str = "COSMO_NERD_TUI_HOME";

/// Tests that change [`ENV`] take this first.
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os(ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    if !cfg!(windows) {
        if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(x).join("cosmo-nerd-tui");
        }
        if let Some(h) = dirs::home_dir() {
            return h.join(".config").join("cosmo-nerd-tui");
        }
    }
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("cosmo-nerd-tui")
}

pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}
