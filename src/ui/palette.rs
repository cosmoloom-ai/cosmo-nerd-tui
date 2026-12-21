//! The command palette (ctrl+k), as Mod+K in the desktop app: the
//! sessions to jump to (those that need you first), the tabs, every
//! action with its key, the worktrees, diagrams and screens, the settings
//! pages, the themes and every command. Typing narrows it.

use super::model::{Menu, MenuItem, Model, Run, State};
use crate::core::keymap::ACTIONS;
use crate::theme::Theme;

/// Actions the palette leaves out: moving around, which it does itself.
const MOVES: &[&str] = &["next_tab", "prev_tab", "tab1", "tab2", "tab3", "tab4", "tab5", "down", "up", "panel_prev", "panel_next", "focus", "leave", "palette", "open"];

/// The settings pages, as the settings list them.
pub const PAGES: &[&str] = &["appearance", "agents", "crews", "background", "editor", "keys", "connections", "files"];

pub fn palette(t: &Theme, m: &Model) -> Menu {
    let w = |k: &str| t.text(&format!("palette.{k}"));
    let mut items = Vec::new();
    // The sessions: who needs you, then who works, then the rest.
    let rank = |s: State| match s {
        State::Waiting => 0,
        State::Working => 1,
        _ => 2,
    };
    let mut order: Vec<usize> = (0..m.sessions.len()).collect();
    order.sort_by_key(|i| rank(m.sessions[*i].state));
    for i in order {
        let s = &m.sessions[i];
        let state = super::pieces::state_label(t, s.state);
        items.push(MenuItem::new(s.title.clone(), format!("{} · {} · {state}", w("session"), s.agent), None, Run::Session(i)));
    }
    for (i, (_, name, _)) in super::pieces::tabs_of(t).into_iter().enumerate() {
        items.push(MenuItem::new(name, format!("{} · {}", w("tab"), i + 1), None, Run::Action(format!("tab{}", i + 1))));
    }
    for (sec, action, _, about) in ACTIONS {
        if !sec.is_empty() || MOVES.contains(action) {
            continue;
        }
        let keys = m.keymap.labels(action).join(" ");
        let detail = if keys.is_empty() { w("action") } else { format!("{} · {keys}", w("action")) };
        items.push(MenuItem::new(about.to_string(), detail, None, Run::Action(action.to_string())));
    }
    for (i, wt) in m.worktrees.iter().enumerate() {
        items.push(MenuItem::new(wt.branch.clone(), w("worktree"), None, Run::Do(format!("palette-worktree {i}"))));
    }
    for (i, (name, _)) in m.diagrams.iter().enumerate() {
        items.push(MenuItem::new(name.clone(), w("diagram"), None, Run::Do(format!("palette-diagram {i}"))));
    }
    for (name, _) in &m.screens {
        items.push(MenuItem::new(name.clone(), w("screen"), None, Run::Command(format!("screen {name}"))));
    }
    for page in PAGES {
        items.push(MenuItem::new(t.text(&format!("settings.{page}")), w("settings"), None, Run::Do(format!("palette-settings {page}"))));
    }
    for (id, _) in crate::theme::available() {
        items.push(MenuItem::new(id.clone(), w("theme"), None, Run::Theme(id)));
    }
    for c in crate::core::commands::COMMANDS {
        items.push(MenuItem::new(format!(":{} {}", c.name, c.usage).trim_end().to_string(), format!("{} · {}", w("command"), c.summary), None, Run::Type(format!("{} ", c.name))));
    }
    Menu::searchable(w("title"), items, t)
}
