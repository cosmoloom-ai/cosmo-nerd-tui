//! Keys: what each one does. `config.toml`'s `[keys]` changes them
//! (`quit = ["ctrl+c", "ctrl+q"]`), `[keys.diagram]` the diagram tab's,
//! `[keys.menu]` and `[keys.question]` those of menus and questions;
//! `[hints]` picks the hints each tab's status line shows.
//!
//! A key is a character (`q`, `L`, `:`, `?`) or a name (`enter`, `esc`,
//! `tab`, `space`, `backspace`, `delete`, `up`, `down`, `left`, `right`,
//! `home`, `end`, `pageup`, `pagedown`, `f1`…`f12`), after `ctrl+`, `alt+`
//! or `shift+` if wanted.

use super::super::ui::model::Tab;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use std::collections::HashMap;

/// A key as written: `ctrl+c`, `L`, `shift+tab`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// A character, or a key's name.
    pub key: Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name {
    Char(char),
    Named(String),
}

const NAMED: &[&str] = &["enter", "esc", "tab", "space", "backspace", "delete", "insert", "up", "down", "left", "right", "home", "end", "pageup", "pagedown"];

impl Key {
    pub fn parse(s: &str) -> Result<Key, String> {
        let mut k = Key { ctrl: false, alt: false, shift: false, key: Name::Char(' ') };
        let mut rest = s.trim();
        if rest.is_empty() {
            return Err("an empty key".into());
        }
        // `+` alone, or after a modifier (`ctrl++`), is the plus key.
        loop {
            let lower = rest.to_ascii_lowercase();
            let Some((m, after)) = ["ctrl+", "control+", "c-", "alt+", "meta+", "m-", "shift+", "s-"].iter().find_map(|m| lower.strip_prefix(m).map(|_| (*m, &rest[m.len()..]))) else { break };
            if after.is_empty() {
                break;
            }
            match m {
                "ctrl+" | "control+" | "c-" => k.ctrl = true,
                "alt+" | "meta+" | "m-" => k.alt = true,
                _ => k.shift = true,
            }
            rest = after;
        }
        let mut chars = rest.chars();
        k.key = match (chars.next(), chars.next()) {
            (Some(c), None) => Name::Char(c),
            _ => {
                let name = rest.to_ascii_lowercase();
                let name = match name.as_str() {
                    "escape" => "esc".to_string(),
                    "return" | "cr" => "enter".to_string(),
                    "del" => "delete".to_string(),
                    "bs" => "backspace".to_string(),
                    "pgup" => "pageup".to_string(),
                    "pgdn" | "pgdown" => "pagedown".to_string(),
                    _ => name,
                };
                let f_key = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
                if !NAMED.contains(&name.as_str()) && !f_key {
                    return Err(format!("\"{s}\" is not a key: a character, or {}, f1…f12", NAMED.join(", ")));
                }
                Name::Named(name)
            }
        };
        Ok(k)
    }

    /// Whether a key press is this key.
    pub fn matches(&self, code: KeyCode, mods: KeyModifiers) -> bool {
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        let alt = mods.contains(KeyModifiers::ALT);
        let shift = mods.contains(KeyModifiers::SHIFT);
        if ctrl != self.ctrl || alt != self.alt {
            return false;
        }
        match (&self.key, code) {
            // A character carries its own case: `L` is shift+l.
            (Name::Char(c), KeyCode::Char(got)) => {
                // Without the kitty protocol, terminals send ctrl+\ ] ^ _
                // as the bytes of ctrl+4 5 6 7.
                let alias = match got {
                    '4' => '\\',
                    '5' => ']',
                    '6' => '^',
                    '7' => '_',
                    other => other,
                };
                if self.ctrl && alias == *c {
                    return true;
                }
                if self.ctrl || self.alt {
                    got.eq_ignore_ascii_case(c) && (!self.shift || shift || got.is_uppercase())
                } else {
                    got == *c
                }
            }
            (Name::Named(n), KeyCode::Char(' ')) => n == "space" && !self.shift,
            (Name::Named(n), KeyCode::BackTab) => n == "tab" && self.shift,
            (Name::Named(n), code) => {
                let name = match code {
                    KeyCode::Enter => "enter".to_string(),
                    KeyCode::Esc => "esc".into(),
                    KeyCode::Tab => "tab".into(),
                    KeyCode::Backspace => "backspace".into(),
                    KeyCode::Delete => "delete".into(),
                    KeyCode::Insert => "insert".into(),
                    KeyCode::Up => "up".into(),
                    KeyCode::Down => "down".into(),
                    KeyCode::Left => "left".into(),
                    KeyCode::Right => "right".into(),
                    KeyCode::Home => "home".into(),
                    KeyCode::End => "end".into(),
                    KeyCode::PageUp => "pageup".into(),
                    KeyCode::PageDown => "pagedown".into(),
                    KeyCode::F(n) => format!("f{n}"),
                    _ => return false,
                };
                *n == name && self.shift == shift
            }
            _ => false,
        }
    }

    /// As `config.toml` writes it: `ctrl+\\`, `q`, `shift+tab`.
    pub fn spec(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("ctrl+");
        }
        if self.alt {
            s.push_str("alt+");
        }
        if self.shift && matches!(self.key, Name::Named(_)) {
            s.push_str("shift+");
        }
        match &self.key {
            Name::Char(c) => s.push(*c),
            Name::Named(n) => s.push_str(n),
        }
        s
    }

    /// As a hint shows it: `^\`, `q`, `enter`, `S-tab`.
    pub fn label(&self) -> String {
        let key = match &self.key {
            Name::Char(c) => c.to_string(),
            Name::Named(n) => n.clone(),
        };
        let mut s = String::new();
        if self.ctrl {
            s.push('^');
        }
        if self.alt {
            s.push_str("M-");
        }
        if self.shift && matches!(self.key, Name::Named(_)) {
            s.push_str("S-");
        }
        s + &key
    }
}

/// Every action, by section: (section, action, default keys, what it does).
/// The section is `[keys]` (""), `[keys.diagram]`, `[keys.sheet]`, `[keys.menu]` or `[keys.question]`.
pub const ACTIONS: &[(&str, &str, &[&str], &str)] = &[
    ("", "quit", &["ctrl+c"], "leave (asks first; pressed again there, leaves)"),
    ("", "command", &[":"], "the command line"),
    ("", "help", &["?"], "every command"),
    ("", "next_tab", &["tab"], "the next tab"),
    ("", "prev_tab", &["shift+tab"], "the tab before"),
    ("", "tab1", &["1"], "the first tab"),
    ("", "tab2", &["2"], "the second tab"),
    ("", "tab3", &["3"], "the third tab"),
    ("", "tab4", &["4"], "the fourth tab"),
    ("", "tab5", &["5"], "the fifth tab"),
    ("", "themes", &["t"], "the theme picker (not in Diagrams: there t is the box's type)"),
    ("", "settings", &[","], "the settings (:settings)"),
    ("", "layout", &[], "the settings, at the layout (no key unless you give it one)"),
    ("", "new", &["n"], "Sessions, Code: a new session, as a tree (agents with their model and effort, crews, a terminal, a past one)"),
    ("", "code", &["e"], "Sessions: its code, in Neovim"),
    ("", "open_file", &["o"], "Code: open a file"),
    ("", "focus", &["enter"], "into the tab's pane (the chat, the agent's terminal, Neovim); on Worktrees its menu; Screens: open in the browser"),
    ("", "leave", &["esc"], "out of the pane: the chat, Neovim in Normal mode (an agent's terminal keeps esc)"),
    ("", "leave_pane", &["shift+esc"], "out of any pane, an agent's terminal and Neovim's Insert mode too; it never goes to the program (the prefix does the same)"),
    ("", "panel_prev", &["h", "left"], "Sessions, Code: the panel before (sessions, worktrees, the pane)"),
    ("", "panel_next", &["l", "right"], "Sessions, Code: the next panel"),
    ("", "menu", &["m"], "the picked one's menu, as a right click"),
    ("", "palette", &["ctrl+k"], "the command palette: every action, session, worktree, tab and setting"),
    ("", "interrupt", &["s"], "Sessions: stop the agent's turn (the session stays)"),
    ("", "down", &["j", "down"], "the next one in the panel (sessions, worktrees; the pane: scroll); Screens, Diagrams too"),
    ("", "up", &["k", "up"], "the one before"),
    ("", "open", &[], "Screens: open in the browser (enter does it too)"),
    ("", "wt_down", &["J"], "the next worktree (Code works in it, new agents start in it)"),
    ("", "wt_up", &["K"], "the worktree before"),
    ("", "changes", &["g"], "the checkout's changed files (:changes)"),
    ("", "inbox", &["i"], "questions and approvals waiting (:inbox)"),
    ("", "view", &["v"], "Sessions: the chat or the agent's own terminal"),
    ("diagram", "add", &["a"], "a new box"),
    ("diagram", "connect", &["c"], "a line from the picked box to the next one clicked"),
    ("diagram", "rename", &["e"], "rename the picked box"),
    ("diagram", "type", &["t"], "the picked box's next type"),
    ("diagram", "delete", &["x", "delete"], "delete what is picked"),
    ("diagram", "arrange", &["L"], "lay every box out again"),
    ("diagram", "undo", &["u"], "undo"),
    ("diagram", "redo", &["r"], "redo"),
    ("diagram", "save", &["s"], "save"),
    ("diagram", "fit", &["f"], "fit the diagram in view"),
    ("diagram", "next_box", &["n"], "pick the next box"),
    ("diagram", "prev_box", &["N"], "pick the box before"),
    ("diagram", "left", &["left"], "move the picked box"),
    ("diagram", "right", &["right"], "move the picked box"),
    ("diagram", "up", &["up"], "move the picked box"),
    ("diagram", "down", &["down"], "move the picked box"),
    ("diagram", "pan_left", &["shift+left"], "move the view (the arrows too, with nothing picked)"),
    ("diagram", "pan_right", &["shift+right"], "move the view"),
    ("diagram", "pan_up", &["shift+up"], "move the view"),
    ("diagram", "pan_down", &["shift+down"], "move the view"),
    ("diagram", "zoom_in", &["="], "zoom in (ctrl+wheel too)"),
    ("diagram", "zoom_out", &["-"], "zoom out"),
    ("ask", "send", &["enter"], "send what is written to the agent"),
    ("ask", "target", &["tab"], "where it goes: a quick change, a new session, a session that runs"),
    ("ask", "target_back", &["shift+tab"], "where it goes: the one before"),
    ("sheet", "up", &["k", "up"], "Project, Settings: the row before"),
    ("sheet", "down", &["j", "down"], "the next row"),
    ("sheet", "in", &["l", "right"], "from the list on the left to its rows; a choice: the next value"),
    ("sheet", "out", &["h", "left"], "back to the list on the left; a choice: the value before"),
    ("sheet", "back", &["esc"], "back to the list on the left; there, Settings closes"),
    ("sheet", "pick", &["enter", "space"], "the row's own action: switch, change, open"),
    ("sheet", "add", &["a"], "add one (a requirement, a note, a project)"),
    ("sheet", "edit", &["e"], "edit the picked one"),
    ("sheet", "delete", &["d", "delete"], "delete the picked one"),
    ("sheet", "make", &["g"], "have the agent make it (intent, requirements, tasks, a design step)"),
    ("chat", "send", &["enter"], "send the message (to a question waiting: the answer)"),
    ("chat", "newline", &["alt+enter", "shift+enter", "ctrl+j"], "a new line in the message"),
    ("chat", "older", &["up"], "an empty box: the messages you sent before"),
    ("chat", "newer", &["down"], "back toward the newest"),
    ("chat", "scroll_up", &["pageup", "shift+up"], "scroll back"),
    ("chat", "scroll_down", &["pagedown", "shift+down"], "scroll toward the newest"),
    ("chat", "allow", &["y"], "an empty box, a card waiting: allow it"),
    ("chat", "deny", &["n"], "an empty box, a card waiting: deny it"),
    ("menu", "down", &["j", "down"], "the next item"),
    ("menu", "up", &["k", "up"], "the item before"),
    ("menu", "pick", &["enter"], "pick it"),
    ("menu", "close", &["esc", "q"], "close it"),
    ("menu", "open", &["l", "right"], "in a tree: open the branch, or go into it"),
    ("menu", "fold", &["h", "left"], "in a tree: close the branch, or go to the one it is in"),
    ("question", "yes", &["y"], "the risky answer (the layoff)"),
    ("question", "no", &["n", "esc"], "the safe answer"),
];

/// The hints each tab shows, by default.
pub const HINTS: &[(&str, &[&str])] = &[
    ("sessions", &["focus", "panels", "switch", "menu", "new", "view", "tabs", "palette", "quit"]),
    ("code", &["focus", "panels", "tabs", "open_file", "theme", "palette", "quit"]),
    ("chat", &["send", "newline", "leave", "palette", "quit"]),
    ("agent", &["leave_pane", "palette"]),
    ("editor", &["leave_normal", "leave_pane", "next_tab", "palette", "quit"]),
    ("diagrams", &["ask", "add", "connect", "rename", "type", "delete", "arrange", "undo", "save", "command"]),
    ("ask", &["ask_send", "ask_to", "leave", "palette"]),
    ("screens", &["open", "pick", "menu", "tabs", "palette", "theme"]),
    ("project", &["tabs", "command", "settings", "theme", "quit"]),
];

/// The hints there are: (hint, the actions whose keys it shows).
pub const HINT_KEYS: &[(&str, &[&str])] = &[
    ("prefix", &[]),
    ("command", &["command"]),
    ("help", &["help"]),
    ("new", &["new"]),
    ("switch", &["down", "up"]),
    ("pick", &["down", "up"]),
    ("tabs", &["tab1", "tab2", "tab3", "tab4", "tab5"]),
    ("next_tab", &["next_tab"]),
    ("empty_tab", &["next_tab"]),
    ("send", &["chat.send"]),
    ("newline", &["chat.newline"]),
    ("focus", &["focus"]),
    ("leave", &["leave"]),
    ("leave_normal", &["leave"]),
    ("leave_pane", &["leave_pane"]),
    ("panels", &["panel_prev", "panel_next"]),
    ("menu", &["menu"]),
    ("palette", &["palette"]),
    ("interrupt", &["interrupt"]),
    ("view", &["view"]),
    ("settings", &["settings"]),
    ("code", &["code"]),
    ("theme", &["themes"]),
    ("layout", &["layout"]),
    ("quit", &["quit"]),
    ("open_file", &["open_file"]),
    ("open", &["focus"]),
    ("add", &["diagram.add"]),
    ("connect", &["diagram.connect"]),
    ("rename", &["diagram.rename"]),
    ("type", &["diagram.type"]),
    ("delete", &["diagram.delete"]),
    ("arrange", &["diagram.arrange"]),
    ("undo", &["diagram.undo"]),
    ("redo", &["diagram.redo"]),
    ("save", &["diagram.save"]),
    ("fit", &["diagram.fit"]),
    ("ask", &["focus"]),
    ("ask_send", &["ask.send"]),
    ("ask_to", &["ask.target"]),
];

/// The keys in use.
#[derive(Clone, Debug)]
pub struct Keymap {
    /// "action" or "section.action" → its keys.
    keys: HashMap<String, Vec<Key>>,
    pub prefix: Key,
    hints: HashMap<String, Vec<String>>,
    /// Your own command names: name → what it runs.
    pub aliases: HashMap<String, String>,
}

impl Default for Keymap {
    fn default() -> Self {
        let keys = ACTIONS.iter().map(|(sec, a, ks, _)| (full(sec, a), ks.iter().filter_map(|k| Key::parse(k).ok()).collect())).collect();
        let hints = HINTS.iter().map(|(t, v)| (t.to_string(), v.iter().map(|s| s.to_string()).collect())).collect();
        Keymap { keys, prefix: Key::parse("ctrl+\\").expect("the prefix parses"), hints, aliases: HashMap::new() }
    }
}

fn full(section: &str, action: &str) -> String {
    if section.is_empty() { action.to_string() } else { format!("{section}.{action}") }
}

impl Keymap {
    /// The keymap `config.toml` asks for, and what in it is wrong.
    pub fn from_config(keys: &toml::Table, hints: &HashMap<String, Vec<String>>, aliases: &HashMap<String, String>, prefix: &str) -> (Keymap, Vec<String>) {
        let mut km = Keymap::default();
        let mut warn = vec![];
        match Key::parse(prefix) {
            Ok(k) => km.prefix = k,
            Err(e) => warn.push(format!("prefix: {e}")),
        }
        let mut set = |section: &str, table: &toml::Table, warn: &mut Vec<String>| {
            for (action, v) in table {
                if section.is_empty() && v.is_table() {
                    continue;
                }
                let name = full(section, action);
                let at = if section.is_empty() { format!("keys.{action}") } else { format!("keys.{section}.{action}") };
                if !ACTIONS.iter().any(|(s, a, _, _)| *s == section && a == action) {
                    let known: Vec<&str> = ACTIONS.iter().filter(|(s, _, _, _)| *s == section).map(|(_, a, _, _)| *a).collect();
                    let near = crate::theme::user::nearest(action, &known).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
                    warn.push(format!("{at} is not an action{near}: {}", known.join(", ")));
                    continue;
                }
                let list: Vec<String> = match v {
                    toml::Value::String(s) => vec![s.clone()],
                    toml::Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                    _ => {
                        warn.push(format!("{at}: a key (\"q\") or a list ([\"q\", \"esc\"])"));
                        continue;
                    }
                };
                let mut parsed = vec![];
                for k in &list {
                    match Key::parse(k) {
                        Ok(k) => parsed.push(k),
                        Err(e) => warn.push(format!("{at}: {e}")),
                    }
                }
                km.keys.insert(name, parsed);
            }
        };
        set("", keys, &mut warn);
        for (section, v) in keys {
            if let Some(t) = v.as_table() {
                if ["diagram", "sheet", "chat", "ask", "menu", "question"].contains(&section.as_str()) {
                    set(section, t, &mut warn);
                } else {
                    warn.push(format!("keys.{section}: the sections are diagram, sheet, chat, ask, menu and question"));
                }
            }
        }
        for (tab, list) in hints {
            if !crate::theme::TAB_IDS.contains(&tab.as_str()) && !["chat", "agent", "editor", "ask"].contains(&tab.as_str()) {
                warn.push(format!("hints.{tab} is not a tab ({}), chat, agent, editor or ask", crate::theme::TAB_IDS.join(", ")));
                continue;
            }
            for h in list {
                if !HINT_KEYS.iter().any(|(n, _)| n == h) {
                    let known: Vec<&str> = HINT_KEYS.iter().map(|(n, _)| *n).collect();
                    let near = crate::theme::user::nearest(h, &known).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
                    warn.push(format!("hints.{tab}: \"{h}\" is not a hint{near}"));
                }
            }
            km.hints.insert(tab.clone(), list.iter().filter(|h| HINT_KEYS.iter().any(|(n, _)| n == *h)).cloned().collect());
        }
        for (name, run) in aliases {
            if name.is_empty() || name.contains(char::is_whitespace) {
                warn.push(format!("aliases: \"{name}\" is not one word"));
            } else if super::commands::lookup(name).is_some() {
                warn.push(format!("aliases.{name}: :{name} is a command already"));
            } else {
                km.aliases.insert(name.clone(), run.clone());
            }
        }
        (km, warn)
    }

    /// Whether a key press does `action` ("quit", "diagram.add" …).
    pub fn is(&self, action: &str, code: KeyCode, mods: KeyModifiers) -> bool {
        self.keys.get(action).is_some_and(|ks| ks.iter().any(|k| k.matches(code, mods)))
    }

    /// The first action of `section` a key press does.
    pub fn action(&self, section: &str, code: KeyCode, mods: KeyModifiers) -> Option<&'static str> {
        ACTIONS.iter().filter(|(s, _, _, _)| *s == section).map(|(s, a, _, _)| (full(s, a), *a)).find(|(f, _)| self.is(f, code, mods)).map(|(_, a)| a)
    }

    /// The keys of an action, as `config.toml` writes them.
    pub fn specs(&self, action: &str) -> Vec<String> {
        self.keys.get(action).map(|ks| ks.iter().map(Key::spec).collect()).unwrap_or_default()
    }

    /// The keys of an action, as hints show them.
    pub fn labels(&self, action: &str) -> Vec<String> {
        self.keys.get(action).map(|ks| ks.iter().map(Key::label).collect()).unwrap_or_default()
    }

    /// A hint's keys: `j/k`, `1-4`, `^\`.
    pub fn hint_label(&self, hint: &str) -> String {
        if hint == "prefix" {
            return self.prefix.label();
        }
        if hint == "leave_pane" {
            // Where shift+esc is not told apart (no kitty keyboard
            // protocol), the prefix does it: both are shown.
            let mut all = self.labels("leave_pane");
            all.truncate(1);
            all.push(self.prefix.label());
            return all.join("/");
        }
        let actions = HINT_KEYS.iter().find(|(n, _)| *n == hint).map(|(_, a)| *a).unwrap_or(&[]);
        let firsts: Vec<String> = actions.iter().filter_map(|a| self.labels(a).into_iter().next()).collect();
        if firsts == ["1", "2", "3", "4", "5"] {
            return "1-5".into();
        }
        firsts.join("/")
    }

    /// The hints a tab shows: (keys, hint).
    pub fn hints(&self, tab: Tab) -> Vec<(String, String)> {
        self.hints_of(crate::ui::tree::tab_id(tab))
    }

    /// The hints of a tab or of the chat (`chat`).
    pub fn hints_of(&self, id: &str) -> Vec<(String, String)> {
        self.hints.get(id).map(|v| v.iter().map(|h| (self.hint_label(h), h.clone())).filter(|(k, _)| !k.is_empty()).collect()).unwrap_or_default()
    }

    /// The answer keys of a question, as shown: (yes, no).
    pub fn answers(&self) -> (String, String) {
        let first = |a: &str| self.labels(a).into_iter().next().unwrap_or_default();
        (first("question.yes"), first("question.no"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_and_match() {
        let k = |s: &str| Key::parse(s).unwrap();
        let none = KeyModifiers::NONE;
        assert!(k("q").matches(KeyCode::Char('q'), none));
        assert!(!k("q").matches(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(k("ctrl+c").matches(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(k("L").matches(KeyCode::Char('L'), KeyModifiers::SHIFT));
        assert!(!k("l").matches(KeyCode::Char('L'), KeyModifiers::SHIFT));
        assert!(k("shift+tab").matches(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert!(k("Escape").matches(KeyCode::Esc, none));
        assert!(k("space").matches(KeyCode::Char(' '), none));
        assert!(k("f5").matches(KeyCode::F(5), none));
        assert!(k("ctrl++").matches(KeyCode::Char('+'), KeyModifiers::CONTROL));
        assert!(k("ctrl+\\").matches(KeyCode::Char('4'), KeyModifiers::CONTROL), "as terminals send it");
        assert!(k("ctrl+\\").matches(KeyCode::Char('\\'), KeyModifiers::CONTROL), "with the kitty protocol");
        assert_eq!(k("ctrl+\\").label(), "^\\");
        for spec in ["ctrl+c", "shift+tab", "L", "ctrl+\\", "alt+enter", "f5"] {
            assert_eq!(k(spec).spec(), spec);
            assert_eq!(Key::parse(&k(spec).spec()).unwrap(), k(spec));
        }
        assert!(Key::parse("hyper+x").is_err());
        assert!(Key::parse("enterr").is_err());
    }

    #[test]
    fn the_config_rebinds_keys_hints_and_aliases() {
        let keys: toml::Table = toml::from_str("quit = \"ctrl+q\"\ndown = [\"n\", \"down\"]\nqiut = \"x\"\n[diagram]\nadd = \"+\"\n").unwrap();
        let hints: HashMap<String, Vec<String>> = [("sessions".to_string(), vec!["switch".to_string(), "quit".to_string(), "nope".to_string()])].into();
        let aliases: HashMap<String, String> = [("ship".to_string(), "standup".to_string()), ("fire".to_string(), "x".to_string())].into();
        let (km, warn) = Keymap::from_config(&keys, &hints, &aliases, "ctrl+a");
        assert!(km.is("quit", KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(!km.is("quit", KeyCode::Char('q'), KeyModifiers::NONE), "replaced, not added");
        assert_eq!(km.action("diagram", KeyCode::Char('+'), KeyModifiers::NONE), Some("add"));
        assert_eq!(km.hints(Tab::Sessions), vec![("n/k".to_string(), "switch".to_string()), ("^q".to_string(), "quit".to_string())]);
        assert_eq!(km.hint_label("tabs"), "1-5");
        assert_eq!(km.prefix.label(), "^a");
        assert_eq!(km.aliases.get("ship").map(String::as_str), Some("standup"));
        assert_eq!(warn.len(), 3, "{warn:?}");
        assert!(warn.iter().any(|w| w.contains("did you mean quit")), "{warn:?}");
        // The defaults give the hints the app always had.
        let d = Keymap::default();
        let labels: Vec<String> = d.hints(Tab::Sessions).into_iter().map(|(k, _)| k).collect();
        assert_eq!(labels, ["enter", "h/l", "j/k", "m", "n", "v", "1-5", "^k", "^c"]);
    }

    #[test]
    fn shift_esc_leaves_any_pane() {
        let d = Keymap::default();
        assert!(d.is("leave_pane", KeyCode::Esc, KeyModifiers::SHIFT));
        assert!(!d.is("leave_pane", KeyCode::Esc, KeyModifiers::NONE), "esc stays the program's");
        // Where shift+esc reads as esc, the prefix does it: both shown.
        assert_eq!(d.hint_label("leave_pane"), "S-esc/^\\");
    }
}
