//! The TUI's settings (`config.toml` in [`crate::paths::config_dir`]).
//! Everything is optional; a file that cannot be read leaves the defaults
//! and says why.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// The theme's id (built-in or one of yours).
    pub theme: String,
    /// Overrides the theme's layout (orbit, cockpit, arcade, zen, or yours).
    pub layout: Option<String>,
    /// Art and spinners move. Off: everything stays still.
    pub animations: bool,
    /// Frames per second while something moves.
    pub fps: u32,
    /// Show the theme's art at all.
    pub art: bool,
    /// Start new sessions in their own git worktree (else in the checkout).
    pub worktrees: bool,
    /// The agent new sessions start with (a Cosmo agent id: claude_code, codex …).
    pub agent: Option<String>,
    /// Watch the theme file and reload it when it changes.
    pub live_reload: bool,
    /// Mouse: click, drag, scroll.
    pub mouse: bool,
    /// The key before Cosmo's own keys while a terminal (an agent, Neovim)
    /// has every other key. Pressed twice, it goes to the terminal.
    pub prefix: String,
    /// The Neovim the Code tab runs.
    pub editor: String,
    /// What keys do: `quit = ["q", "ctrl+c"]`; `[keys.diagram]`,
    /// `[keys.menu]`, `[keys.question]` for those places.
    pub keys: toml::Table,
    /// The hints each tab shows: `sessions = ["new", "switch", "quit"]`.
    pub hints: HashMap<String, Vec<String>>,
    /// Your own commands: `ship = "standup"`, then `:ship`.
    pub aliases: HashMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Config { theme: "orbit".into(), layout: None, animations: true, fps: 12, art: true, worktrees: true, agent: None, live_reload: true, mouse: true, prefix: "ctrl+\\".into(), editor: "nvim".into(), keys: Default::default(), hints: HashMap::new(), aliases: HashMap::new() }
    }
}

impl Config {
    /// The settings, and what was wrong with the file if anything.
    pub fn load() -> (Config, Option<String>) {
        let path = paths::config_file();
        let Ok(text) = std::fs::read_to_string(&path) else { return (Config::default(), None) };
        match toml::from_str::<Config>(&text) {
            Ok(mut c) => {
                c.fps = c.fps.clamp(1, 60);
                (c, None)
            }
            Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
        }
    }

    /// The keys, hints and aliases asked for, and what in them is wrong.
    pub fn keymap(&self) -> (crate::core::keymap::Keymap, Vec<String>) {
        crate::core::keymap::Keymap::from_config(&self.keys, &self.hints, &self.aliases, &self.prefix)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = paths::config_file();
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let c: Config = toml::from_str("theme = \"kosmos\"\nfps = 30").unwrap();
        assert_eq!(c.theme, "kosmos");
        assert_eq!(c.fps, 30);
        assert!(c.animations && c.worktrees);
    }
}
