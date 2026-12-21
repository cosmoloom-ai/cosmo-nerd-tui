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
    /// In Neovim's Normal mode the tab keys (Tab, shift+Tab) move between
    /// the TUI's tabs; while you type (Insert mode) they stay Neovim's.
    pub normal_mode_tabs: bool,
    /// The cursor's shape: block, bar, underline (each with -blink), or
    /// program (the pane's program chooses, as Neovim's bar in Insert mode).
    pub cursor: String,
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
        Config { theme: "orbit".into(), layout: None, animations: true, fps: 12, art: true, worktrees: true, agent: None, live_reload: true, mouse: true, prefix: "ctrl+\\".into(), editor: "nvim".into(), normal_mode_tabs: true, cursor: "block".into(), keys: Default::default(), hints: HashMap::new(), aliases: HashMap::new() }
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
                if crate::ui::cursor::parse(&c.cursor).is_none() {
                    let bad = std::mem::replace(&mut c.cursor, "block".into());
                    return (c, Some(format!("{}: cursor = \"{bad}\" is not one of {}; block it is", path.display(), crate::ui::cursor::VALUES.join(", "))));
                }
                (c, None)
            }
            Err(e) => (Config::default(), Some(format!("{}: {e}", path.display()))),
        }
    }

    /// The keys, hints and aliases asked for, and what in them is wrong.
    pub fn keymap(&self) -> (crate::core::keymap::Keymap, Vec<String>) {
        crate::core::keymap::Keymap::from_config(&self.keys, &self.hints, &self.aliases, &self.prefix)
    }

    /// Sets one setting in `config.toml` (`["layout"]`, `["keys", "diagram",
    /// "add"]`), keeping the rest of the file and its comments; `None`
    /// takes it out.
    pub fn write(at: &[&str], value: Option<toml_edit::Item>) -> anyhow::Result<()> {
        let path = paths::config_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(anyhow::anyhow!("{}: {e}", path.display())),
        };
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let Some((last, tables)) = at.split_last() else { return Ok(()) };
        let mut table = doc.as_table_mut();
        for name in tables {
            let entry = table.entry(name).or_insert_with(|| {
                let mut t = toml_edit::Table::new();
                t.set_implicit(true);
                toml_edit::Item::Table(t)
            });
            table = entry.as_table_mut().ok_or_else(|| anyhow::anyhow!("{}: {name} is not a table", path.display()))?;
        }
        match value {
            Some(v) => _ = table.insert(last, v),
            None => _ = table.remove(last),
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&path, doc.to_string())?;
        Ok(())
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
    fn a_setting_is_written_and_the_comments_stay() {
        let _g = paths::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("cnt-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: tests that change the config folder hold paths::TEST_LOCK.
        unsafe { std::env::set_var(paths::ENV, &dir) };
        std::fs::write(paths::config_file(), "# mine\ntheme = \"kosmos\" # the dark one\n").unwrap();
        Config::write(&["layout"], Some(toml_edit::value("zen"))).unwrap();
        Config::write(&["keys", "diagram", "add"], Some(toml_edit::value(toml_edit::Array::from_iter(["+"])))).unwrap();
        let text = std::fs::read_to_string(paths::config_file()).unwrap();
        assert!(text.contains("# mine") && text.contains("# the dark one"), "{text}");
        let c: Config = toml::from_str(&text).unwrap();
        assert_eq!((c.theme.as_str(), c.layout.as_deref()), ("kosmos", Some("zen")));
        assert!(c.keys["diagram"]["add"].as_array().is_some(), "{text}");
        Config::write(&["layout"], None).unwrap();
        let c: Config = toml::from_str(&std::fs::read_to_string(paths::config_file()).unwrap()).unwrap();
        assert_eq!(c.layout, None);
        // SAFETY: as above.
        unsafe { std::env::remove_var(paths::ENV) };
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let c: Config = toml::from_str("theme = \"kosmos\"\nfps = 30").unwrap();
        assert_eq!(c.theme, "kosmos");
        assert_eq!(c.fps, 30);
        assert!(c.animations && c.worktrees);
    }
}
