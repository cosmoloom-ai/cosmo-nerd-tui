//! The pieces a layout is made of (`sessions`, `tabs`, `status` …): what
//! each draws and the options it takes. [`super::layouts`] places them
//! and draws their frames; `cosmo-nerd-tui layout pieces` lists them.

use super::canvas;
use super::model::{Level, Model, State, Tab};
use super::mouse::Act;
use super::tree::{Node, parse_bool};
use super::widgets::{self, cut, fg, fill, on, session_lines, state_mark, worktree_line};
use crate::core::diagram::Pick;
use crate::theme::{Border, Icons, TabAlign, TabLook, TabPos, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

/// A piece: its name, what it shows, its own options, its frame.
pub struct Piece {
    pub name: &'static str,
    pub about: &'static str,
    /// Options besides [`COMMON`]: (name, what it does).
    pub opts: &'static [(&'static str, &'static str)],
    /// Drawn in a panel unless `frame=off`: (title, icon, focused).
    pub panel: Option<(&'static str, &'static str, bool)>,
    /// Can sit in a `line`.
    pub inline: bool,
}

/// Options every piece takes.
pub const COMMON: &[(&str, &str)] = &[
    ("id", "a name for the theme's [panels.<id>]"),
    ("hidden", "not drawn"),
    ("pad", "space inside it: 1, or 1,2 (top and bottom, sides), or 1,2,3,4 (top, right, bottom, left)"),
    ("bg", "fills it with a colour first"),
    ("frame", "panel (the theme's border and a title), box (a plain border), off"),
    ("title", "the frame's title; {placeholders} work"),
    ("icon", "the glyph before the title (a [glyphs] name; \"\" for none)"),
    ("focus", "drawn as the focused panel"),
    ("border", "its frame's border: rounded, plain, double, thick, ascii, pixel, block, none"),
    ("titles", "upper or normal, inside it"),
    ("align", "start, center or end: in a line or layers, and for its text"),
    ("room", "in a line: drawn only when this many more columns are free"),
    ("optional", "in a line: left out when it would cover what is before it"),
    ("colors.<name>", "a palette colour, inside it only"),
];

/// Options a container takes besides [`COMMON`].
pub const CONTAINER_OPTS: &[(&str, &str)] = &[("gap", "cells between the pieces in a column or row")];

const NO: &[(&str, &str)] = &[];

pub const PIECES: &[Piece] = &[
    Piece { name: "main", about: "the open tab: the session's chat or terminal, editor, diagram, screens or project", opts: &[("chat", "terminal: the chat for agents Cosmo reads (on)"), ("cursor", "terminal: the agent's cursor"), ("wrap", "terminal: wrap long lines"), ("inspector", "diagram: the inspector beside the canvas")], panel: None, inline: false },
    Piece { name: "terminal", about: "the selected session: its chat, or the agent's own screen", opts: &[("chat", "the chat for agents Cosmo reads (on; off: always the agent's screen)"), ("cursor", "the agent's blinking cursor (on)"), ("wrap", "wrap long lines (off)")], panel: Some(("{agent} · {title}", "terminal", true)), inline: false },
    Piece { name: "editor", about: "Neovim, in the selected worktree", opts: NO, panel: Some(("Neovim · {code_branch} · {file}", "neovim", true)), inline: false },
    Piece { name: "diagram", about: "the open diagram: drag boxes, right click, drag the empty or scroll to move it, ctrl+scroll to zoom, and the bar to ask an agent", opts: &[("inspector", "what is picked, and add buttons, beside it when wide enough (on)")], panel: Some(("{diagram} · {kind}", "diagram", true)), inline: false },
    Piece { name: "screens", about: "the screens, opened in your browser", opts: NO, panel: Some(("Screens", "screen", true)), inline: false },
    Piece { name: "project", about: "the project: the plan, API contracts, memory, skills, notes", opts: NO, panel: Some(("Project", "project", true)), inline: false },
    Piece { name: "sessions", about: "every session, two lines each", opts: NO, panel: Some(("Sessions {count}", "session", false)), inline: false },
    Piece { name: "crew", about: "sessions as numbered seats with a context gauge", opts: NO, panel: Some(("Crew", "agent", false)), inline: false },
    Piece { name: "cards", about: "sessions as player cards in a row", opts: NO, panel: None, inline: false },
    Piece { name: "sessiontabs", about: "sessions as tabs on one line: 1:branch*", opts: NO, panel: None, inline: true },
    Piece { name: "worktrees", about: "worktrees, then the radar", opts: &[("radar", "the radar under them (on)")], panel: Some(("Worktrees", "worktree", false)), inline: false },
    Piece { name: "telemetry", about: "worktrees, then alerts", opts: NO, panel: Some(("Telemetry", "radar", false)), inline: false },
    Piece { name: "worldmap", about: "worktrees as levels on a map, the mascot under them", opts: &[("art", "the mascot under the map when there is room (on)")], panel: Some(("World map", "planet", false)), inline: false },
    Piece { name: "radar", about: "where two worktrees change the same file", opts: NO, panel: Some(("Radar", "radar", false)), inline: false },
    Piece { name: "diagrams", about: "the diagrams, and a new one", opts: NO, panel: Some(("Diagrams", "diagram", false)), inline: false },
    Piece { name: "tabs", about: "the tabs: a row, or a column when taller than one line", opts: &[("numbers", "1: 2: … before the names"), ("icons", "an icon before the names"), ("short", "four-letter names"), ("side", "in a column: the side its rule is on, left or right")], panel: None, inline: true },
    Piece { name: "status", about: "the mode, key hints and context", opts: &[("style", "bar, arcade or vim"), ("chips", "bar: the mode and the keys on a block of colour (off: coloured letters)"), ("context", "the selected session's context on the right (on)")], panel: None, inline: false },
    Piece { name: "mode", about: "where the keyboard goes (AGENT, NVIM …)", opts: &[("style", "plain, badge (on a block of colour) or vim")], panel: None, inline: true },
    Piece { name: "hints", about: "the key hints", opts: &[("style", "bar, chips (keys on a block of colour), arcade or vim")], panel: None, inline: true },
    Piece { name: "context", about: "the selected session's context, as a meter", opts: &[("width", "the meter's cells (12)")], panel: None, inline: true },
    Piece { name: "segments", about: "powerline segments: the app, workspace, branch", opts: &[("show", "which, in order: logo, workspace, branch")], panel: None, inline: true },
    Piece { name: "stats", about: "working, needing you, the clock", opts: NO, panel: None, inline: true },
    Piece { name: "text", about: "your own text: text \"{workspace} on {branch}\"", opts: &[("color", "its colour"), ("bold", ""), ("italic", ""), ("underline", ""), ("caps", "upper case when the theme's titles are")], panel: None, inline: true },
    Piece { name: "mission", about: "the workspace, branch and mission clock", opts: NO, panel: None, inline: true },
    Piece { name: "scores", about: "1UP, stage and credits", opts: NO, panel: None, inline: true },
    Piece { name: "gauges", about: "meters: working, needs you, live, radar", opts: NO, panel: None, inline: false },
    Piece { name: "mascot", about: "the theme's mascot art, and what it says", opts: &[("bubble", "what it says, under it (on)"), ("slot", "the art slot (mascot)")], panel: None, inline: false },
    Piece { name: "art", about: "a theme's art slot: art badge", opts: NO, panel: None, inline: false },
    Piece { name: "banner", about: "the theme's banner art, or its banner text in a block font", opts: &[("text", "the text when the theme has no banner")], panel: None, inline: false },
    Piece { name: "ticker", about: "the notices, scrolling", opts: &[("speed", "cells a second (8)")], panel: None, inline: false },
    Piece { name: "rule", about: "a line across", opts: &[("notice", "the notice that matters most, on its right"), ("char", "what it is drawn with (─)")], panel: None, inline: false },
    Piece { name: "blank", about: "empty space", opts: NO, panel: None, inline: true },
];

pub fn find(name: &str) -> Option<&'static Piece> {
    PIECES.iter().find(|p| p.name == name)
}

/// Is `key = value` an option `kind` takes, with a value it understands?
pub fn check_opt(kind: &str, key: &str, value: &str) -> Result<(), String> {
    let key = key.to_ascii_lowercase().replace('-', "_");
    if let Some(name) = key.strip_prefix("colors.") {
        if name.is_empty() {
            return Err("colors.<name> needs a palette name".into());
        }
        return match crate::theme::color::Paint::parse(value) {
            crate::theme::color::Paint::Transparent => Err(format!("colors.{name} cannot be transparent")),
            _ => Ok(()),
        };
    }
    if ["size", "if", "else"].contains(&key.as_str()) {
        return Ok(());
    }
    let container = super::tree::CONTAINERS.contains(&kind);
    let own = find(kind).map(|p| p.opts).unwrap_or(if container { CONTAINER_OPTS } else { NO });
    if !COMMON.iter().chain(own.iter()).any(|(k, _)| *k == key) {
        let names: Vec<&str> = COMMON.iter().chain(own.iter()).map(|(k, _)| *k).filter(|k| !k.contains('<')).collect();
        let near = crate::theme::user::nearest(&key, &names).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
        return Err(format!("{key} is not an option of {kind}{near}"));
    }
    let one_of = |ok: &[&str]| if ok.contains(&value.trim().to_ascii_lowercase().as_str()) { Ok(()) } else { Err(format!("{key} \"{value}\": {}", ok.join(", "))) };
    let flag = || parse_bool(value).map(|_| ()).ok_or_else(|| format!("{key} \"{value}\": on or off"));
    match key.as_str() {
        "frame" => one_of(&["panel", "box", "off", "none"]),
        "align" => one_of(&["start", "center", "centre", "end", "left", "right"]),
        "titles" => one_of(&["upper", "normal"]),
        "side" => one_of(&["left", "right"]),
        "border" => Border::parse(value).map(|_| ()).ok_or_else(|| format!("border \"{value}\" is not a border")),
        "pad" => pad_of(value).map(|_| ()).ok_or_else(|| format!("pad \"{value}\": 1, 1,2 or 1,2,3,4")),
        "room" | "gap" | "speed" | "width" => value.trim().parse::<u16>().map(|_| ()).map_err(|_| format!("{key} \"{value}\" is not a number")),
        "style" if kind == "mode" => one_of(&["badge", "vim"]),
        "style" => one_of(&["bar", "arcade", "vim"]),
        "show" => value.split(',').map(str::trim).filter(|s| !s.is_empty()).try_for_each(|s| one_of(&["logo", "workspace", "branch"]).and_then(|_| if ["logo", "workspace", "branch"].contains(&s) { Ok(()) } else { Err(format!("show: \"{s}\" is not logo, workspace or branch")) })),
        "hidden" | "focus" | "optional" | "cursor" | "wrap" | "inspector" | "radar" | "art" | "bubble" | "notice" | "numbers" | "icons" | "short" | "context" | "bold" | "italic" | "underline" | "caps" => flag(),
        _ => Ok(()),
    }
}

/// The options of a node that it does not take or cannot use.
pub fn check_opts(n: &Node) -> Vec<String> {
    n.opts.iter().filter_map(|(k, v)| check_opt(&n.kind, k, v).err()).collect()
}

/// Every piece and option, as `cosmo-nerd-tui layout pieces` prints them.
pub fn describe() -> String {
    let mut out = String::new();
    let opts = |out: &mut String, v: &[(&str, &str)]| {
        for (k, about) in v {
            out.push_str(&format!("    {k:<14} {about}\n"));
        }
    };
    out.push_str("Containers: they hold pieces, indented under them.\n");
    for (name, about) in [
        ("column", "pieces one above the other"),
        ("row", "pieces side by side"),
        ("layers", "pieces over each other, each from the top, its size tall"),
        ("line", "one line of text pieces: from the left, align=end from the right, align=center in the middle"),
        ("switch", "the first piece whose `if` holds"),
    ] {
        out.push_str(&format!("  {name:<12} {about}\n"));
    }
    opts(&mut out, CONTAINER_OPTS);
    out.push_str("\nPieces:\n");
    for p in PIECES {
        let mut tags = vec![];
        if p.inline {
            tags.push("fits in a line".to_string());
        }
        if let Some((title, icon, _)) = p.panel {
            tags.push(format!("framed: \"{title}\", icon {icon}"));
        }
        let tags = if tags.is_empty() { String::new() } else { format!("  [{}]", tags.join("; ")) };
        out.push_str(&format!("  {:<12} {}{tags}\n", p.name, p.about));
        opts(&mut out, p.opts);
    }
    out.push_str("\nEvery piece and container also takes:\n");
    opts(&mut out, COMMON);
    out.push_str("\nSizes: 12 (cells), 8+ (at least), 30% , * (the rest), 2* (twice the share), auto (its own size).\n");
    out.push_str("Conditions, after `if`: ");
    out.push_str(&super::tree::VARS.iter().map(|(v, _)| *v).collect::<Vec<_>>().join(", "));
    out.push_str("; compare with == != < <= > >=; join with and, or, not, ( ); `art <slot>` holds when the theme has that art.\n");
    out.push_str("Text placeholders: {workspace} {branch} {clock} {agent} {title} {n} {count} {needs} {file} {diagram} … (docs/layouts.md).\n");
    out
}

/// `pad`: (top, right, bottom, left).
pub fn pad_of(s: &str) -> Option<[u16; 4]> {
    let v: Vec<u16> = s.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    Some(match v[..] {
        [a] => [a, a, a, a],
        [a, b] => [a, b, a, b],
        [a, b, c, d] => [a, b, c, d],
        _ => return None,
    })
}

/// A piece's alignment.
pub fn align_of(n: &Node) -> Option<TabAlign> {
    match n.opt("align")?.trim().to_ascii_lowercase().as_str() {
        "start" | "left" => Some(TabAlign::Start),
        "center" | "centre" => Some(TabAlign::Center),
        "end" | "right" => Some(TabAlign::End),
        _ => None,
    }
}

/// What `{name}` is in titles and texts.
pub fn var(t: &Theme, m: &Model, name: &str) -> Option<String> {
    let s = m.selected_session();
    let doc = m.doc.as_ref();
    Some(match name {
        "workspace" => m.workspace.clone(),
        "branch" => m.branch.clone(),
        "clock" => m.clock.clone(),
        "secs" => ((m.secs as u64) % 60).to_string(),
        "mode" => mode(t, m),
        "count" | "sessions" => m.sessions.len().to_string(),
        "working" => m.working().to_string(),
        "needs" => m.needs_you().to_string(),
        "live" => m.sessions.iter().filter(|s| s.state.live()).count().to_string(),
        "worktrees" => m.worktrees.len().to_string(),
        "radar" => m.radar.len().to_string(),
        "conflicts" => m.radar.iter().filter(|r| r.conflict).count().to_string(),
        "n" => (m.selected + 1).to_string(),
        "agent" => s?.agent.clone(),
        "title" => s?.title.clone(),
        "state" => state_label(t, s?.state),
        "last" => s?.last.clone(),
        "session_branch" => s?.branch.clone()?,
        "file" => m.code_file.clone(),
        "code_branch" => code_branch(m),
        "diagram" => doc?.d.title.clone(),
        "kind" => cosmo_core::i18n::t(&doc?.kind().key()),
        "screen" => m.screens.get(m.sel_screen)?.1.clone(),
        _ => return None,
    })
}

/// `template` with its placeholders; None when one has no value.
pub fn fill_in(t: &Theme, m: &Model, template: &str) -> Option<String> {
    crate::theme::text::fill_in(template, &|k| var(t, m, k))
}

/// A state as the theme words it.
pub fn state_label(t: &Theme, s: State) -> String {
    t.text(&format!("state.{}", s.label().replace(' ', "_")))
}

/// The mode, as the theme words it.
pub fn mode(t: &Theme, m: &Model) -> String {
    use super::model::Focus;
    // Inside a pane: what has the keys; outside: the tab.
    match (m.inside, m.focus) {
        (true, Focus::Chat) => t.text("mode.chat"),
        (true, Focus::Agent) => t.text("mode.agent"),
        (true, Focus::Editor) => t.text("mode.nvim"),
        (true, Focus::Ask) => t.text("mode.ask"),
        _ => t.text(&format!("mode.{}", super::tree::tab_id(m.tab))),
    }
}

/// Whether a piece's panel has the keys: the panel picked on the Sessions
/// and Code tabs, the pane while you are inside it. None: the piece's own.
pub fn focus_of(kind: &str, m: &Model) -> Option<bool> {
    use super::model::Panel;
    if !matches!(m.tab, Tab::Sessions | Tab::Code) {
        return None;
    }
    let panel = match kind {
        "sessions" | "crew" | "cards" | "sessiontabs" => Panel::Sessions,
        "worktrees" | "telemetry" => Panel::Worktrees,
        "terminal" | "editor" | "main" => Panel::Main,
        _ => return None,
    };
    m.panels.set(m.panels.get() | panel.bit());
    Some(m.panel == panel)
}

/// The branch the Code tab opens.
fn code_branch(m: &Model) -> String {
    if let Some(b) = &m.code_branch {
        return b.clone();
    }
    m.sel_worktree.and_then(|i| m.worktrees.get(i)).map(|w| w.branch.clone()).or_else(|| m.selected_session().and_then(|s| s.branch.clone())).unwrap_or_else(|| m.branch.clone())
}

/// Whether a piece has anything to show (a diagram needs one open).
pub fn shows(kind: &str, m: &Model) -> bool {
    kind != "diagram" || m.doc.is_some()
}

/// How wide (row) or tall (column) a piece is when sized `auto`.
pub fn natural(t: &Theme, m: &Model, n: &Node, across: bool) -> Option<u16> {
    let p = find(&n.kind)?;
    if !p.inline {
        return None;
    }
    if !across {
        let lines = if n.kind == "text" { n.arg.as_deref().map(|s| s.lines().count().max(1)).unwrap_or(1) } else { 1 };
        return Some(lines as u16);
    }
    let (spans, _) = spans(t, m, n);
    Some(Line::from(spans).width() as u16)
}

// ---- tabs ---------------------------------------------------------------------------

const TABS: [(Tab, &str, &str, &str); 5] = [
    (Tab::Sessions, "sessions", "Sessions", "session"),
    (Tab::Code, "code", "Code", "code"),
    (Tab::Diagrams, "diagrams", "Diagrams", "diagram"),
    (Tab::Screens, "screens", "Screens", "screen"),
    (Tab::Project, "project", "Project", "project"),
];

/// The tabs in the theme's order: the tab, its name, its icon.
pub fn tabs_of(t: &Theme) -> Vec<(Tab, String, &'static str)> {
    t.tabs
        .order
        .iter()
        .filter_map(|id| TABS.iter().find(|(_, i, _, _)| i == id))
        .map(|(tab, id, name, icon)| (*tab, t.tabs.labels.get(*id).cloned().unwrap_or_else(|| name.to_string()), *icon))
        .collect()
}

/// One tab's text: number, icon, name; the theme's `[tabs]` over the
/// layout's wishes.
fn tab_label(t: &Theme, i: usize, name: &str, icon: &str, numbers: bool, icons: bool) -> String {
    let num = if t.tabs.numbers.unwrap_or(numbers) { format!("{}:", i + 1) } else { String::new() };
    let icon = if t.tabs.icons.unwrap_or(icons) { format!("{} ", t.glyph(icon)) } else { String::new() };
    format!("{num}{icon}{}", t.title(name))
}

/// The open tab's style, and the others'.
fn tab_styles(t: &Theme) -> (Style, Style) {
    match t.tabs.look {
        TabLook::Block => (on(t, "bg", "accent").add_modifier(Modifier::BOLD), fg(t, "dim")),
        TabLook::Underline => (fg(t, "accent").add_modifier(Modifier::BOLD | Modifier::UNDERLINED), fg(t, "dim")),
        TabLook::Brackets => (fg(t, "accent").add_modifier(Modifier::BOLD), fg(t, "dim")),
    }
}

/// The layout draws the tabs (the theme did not move them).
pub fn layout_tabs(t: &Theme) -> bool {
    t.tabs.position == TabPos::Layout
}

/// What a `tabs` piece wants: numbers, icons.
fn tab_wish(n: &Node) -> (bool, bool) {
    let numbers = n.flag("numbers").unwrap_or(false);
    (numbers, n.flag("icons").unwrap_or(!numbers))
}

/// The tabs on a line, and what clicking each span does.
fn tab_spans(t: &Theme, m: &Model, numbers: bool, icons: bool) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let (mut v, mut acts) = (vec![], vec![]);
    let (open, rest) = tab_styles(t);
    for (i, (tab, name, icon)) in tabs_of(t).into_iter().enumerate() {
        let active = m.tab == tab;
        let text = tab_label(t, i, &name, icon, numbers, icons);
        let label = match (t.tabs.look, active) {
            (TabLook::Brackets, true) => format!("[{text}]"),
            _ => format!(" {text} "),
        };
        v.push(Span::styled(label, if active { open } else { rest }));
        v.push(Span::raw(" "));
        acts.extend([Some(Act::Tab(tab)), None]);
    }
    (v, acts)
}

/// Short tabs (`2:code`), for a line that is mostly something else.
fn short_tabs(t: &Theme, m: &Model) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let (mut v, mut acts) = (vec![], vec![]);
    for (i, (tab, name, _)) in tabs_of(t).into_iter().enumerate() {
        let id = TABS.iter().find(|x| x.0 == tab).map(|x| x.1).unwrap_or("");
        // The usual ones have fixed short names; a theme's own names are cut.
        let short = match (t.tabs.labels.contains_key(id), id) {
            (false, "sessions") => "sess".to_string(),
            (false, "diagrams") => "diag".to_string(),
            (false, "screens") => "scrn".to_string(),
            _ => name.to_lowercase().chars().take(4).collect(),
        };
        let label = format!("{}:{}", i + 1, t.title(&short));
        v.push(Span::styled(label, if m.tab == tab { fg(t, "accent").add_modifier(Modifier::BOLD) } else { fg(t, "faint") }));
        v.push(Span::raw(" "));
        acts.extend([Some(Act::Tab(tab)), None]);
    }
    (v, acts)
}

/// The width of a column of tabs.
pub fn side_bar_width(t: &Theme) -> u16 {
    let widest = tabs_of(t).iter().enumerate().map(|(i, (_, name, icon))| tab_label(t, i, name, icon, false, true).width()).max().unwrap_or(4);
    (widest as u16 + 4).clamp(5, 24)
}

/// How a tab bar looks.
#[derive(Clone, Copy)]
pub struct BarLook {
    /// A column's rule is on its left (else its right).
    pub left: bool,
    /// Where a row's tabs sit (None: the theme's).
    pub align: Option<TabAlign>,
    /// Numbers and icons in the labels, if the theme has them.
    pub wish: (bool, bool),
    /// Filled with `surface` first.
    pub fill_bg: bool,
}

/// A tab bar in `bar`: a row (one line high) or a column with a rule.
pub fn tab_bar(t: &Theme, m: &Model, bar: Rect, look: BarLook, buf: &mut Buffer) {
    let BarLook { left, align, wish, fill_bg } = look;
    if fill_bg {
        fill(buf, bar, t, "surface");
    }
    let (numbers, icons) = wish;
    if bar.height == 1 {
        let (spans, acts) = tab_spans(t, m, numbers, icons);
        let line = Line::from(spans);
        let w = (line.width() as u16).min(bar.width);
        let x = match align.unwrap_or(TabAlign::Center) {
            TabAlign::Start => bar.x + 1,
            TabAlign::Center => bar.x + (bar.width - w) / 2,
            TabAlign::End => bar.right().saturating_sub(w + 1),
        };
        let r = Rect { x, width: w, ..bar }.intersection(bar);
        m.hits.spans(r, &line, &acts);
        line.render(r, buf);
        return;
    }
    if bar.width < 2 {
        return;
    }
    // A column: a tab every other row, a rule on the side facing the layout.
    let rule_x = if left { bar.right() - 1 } else { bar.x };
    for y in bar.top()..bar.bottom() {
        if let Some(c) = buf.cell_mut((rule_x, y)) {
            c.set_symbol(if t.icons == Icons::Ascii { "|" } else { "│" }).set_fg(t.c("border").color());
        }
    }
    let inner = Rect { x: if left { bar.x } else { bar.x + 1 }, width: bar.width - 1, ..bar };
    let tabs = tabs_of(t);
    let step: u16 = if inner.height > tabs.len() as u16 * 2 { 2 } else { 1 };
    let used = tabs.len() as u16 * step;
    let top = match align.unwrap_or(TabAlign::Start) {
        TabAlign::Start => inner.y + 1,
        TabAlign::Center => inner.y + inner.height.saturating_sub(used) / 2,
        TabAlign::End => inner.bottom().saturating_sub(used),
    };
    let (open, rest) = tab_styles(t);
    for (i, (tab, name, icon)) in tabs.iter().enumerate() {
        let y = top + i as u16 * step;
        if y >= inner.bottom() {
            break;
        }
        let row = Rect { y, height: 1, ..inner };
        let active = m.tab == *tab;
        let text = tab_label(t, i, name, icon, numbers, icons);
        let w = row.width as usize;
        let label = match (t.tabs.look, active) {
            (TabLook::Brackets, true) => cut(&format!("[{text}]"), w),
            _ => cut(&format!(" {text}"), w),
        };
        if active && t.tabs.look == TabLook::Block {
            buf.set_style(row, open);
        }
        let style = if active { if t.tabs.look == TabLook::Underline { open.remove_modifier(Modifier::UNDERLINED) } else { open } } else { rest };
        buf.set_stringn(row.x, y, format!("{label:<w$}"), w, style);
        if active && t.tabs.look == TabLook::Underline {
            // A bar on the outer edge marks the open tab in a column.
            let x = if left { row.x } else { row.right() - 1 };
            if let Some(c) = buf.cell_mut((x, y)) {
                c.set_symbol(if t.icons == Icons::Ascii { "|" } else { "▌" }).set_fg(t.c("accent").color());
            }
        }
        m.hits.add(row, Act::Tab(*tab));
    }
}

// ---- inline pieces ------------------------------------------------------------------

/// An inline piece as spans, and what clicking each does.
pub fn spans(t: &Theme, m: &Model, n: &Node) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let none = |v: Vec<Span<'static>>| {
        let acts = vec![None; v.len()];
        (v, acts)
    };
    match n.kind.as_str() {
        "text" => none(text_spans(t, m, n)),
        "tabs" if !layout_tabs(t) => (vec![], vec![]),
        "tabs" if n.flag("short") == Some(true) => short_tabs(t, m),
        "tabs" => {
            let (numbers, icons) = tab_wish(n);
            tab_spans(t, m, numbers, icons)
        }
        "sessiontabs" => {
            let (mut v, mut acts) = (vec![], vec![]);
            for (i, s) in m.sessions.iter().enumerate() {
                let flag = match s.state {
                    State::Waiting => "!",
                    State::Working => "*",
                    State::Failed => "x",
                    State::Done => "+",
                    _ => "",
                };
                let label = format!(" {}:{}{flag} ", i + 1, s.branch.clone().unwrap_or_default());
                v.push(if i == m.selected { Span::styled(label, on(t, "bg", "accent")) } else { Span::styled(label, fg(t, if s.state == State::Waiting { "warn" } else { "dim" })) });
                acts.push(Some(Act::Session(i)));
            }
            (v, acts)
        }
        "segments" => {
            let show = n.opt("show").unwrap_or("logo,workspace,branch");
            let parts: Vec<(String, &str, &str)> = show
                .split(',')
                .filter_map(|p| match p.trim() {
                    "logo" => Some((format!("{} cosmo", t.glyph("planet")), "bg", "accent")),
                    "workspace" => Some((format!("{} {}", t.glyph("folder"), m.workspace), "fg", "raised")),
                    "branch" => Some((format!("{} {}", t.glyph("branch"), m.branch), "info", "surface")),
                    _ => None,
                })
                .collect();
            none(widgets::segments(t, &parts).spans)
        }
        "stats" => none(vec![
            state_mark(t, State::Working, m.anim()),
            Span::styled(format!(" {}  ", m.working()), fg(t, "fg")),
            Span::styled(format!("{} {}  ", t.glyph("waiting"), m.needs_you()), fg(t, if m.needs_you() > 0 { "warn" } else { "dim" })),
            Span::styled(format!("{} ", m.clock), fg(t, "dim")),
        ]),
        "scores" => {
            let total_turns: u32 = m.sessions.iter().map(|s| s.turns).sum();
            let score = |label: String, v: String, c: &str| vec![Span::styled(format!("{label} "), fg(t, "dim")), Span::styled(format!("{v}   "), fg(t, c).add_modifier(Modifier::BOLD))];
            let mut sc = score(t.text("scores.player"), format!("{:06}", total_turns * 100), "accent");
            sc.extend(score(t.text("scores.stage"), t.title(&m.workspace), "accent2"));
            sc.extend(score(t.text("scores.credits"), format!("{:02}", m.sessions.iter().filter(|s| s.state.live()).count()), "warn"));
            none(sc)
        }
        "mission" => none(vec![
            Span::styled(t.title(&t.text("mission.label")), fg(t, "dim")),
            Span::styled(t.title(&m.workspace), fg(t, "accent2").add_modifier(Modifier::BOLD)),
            Span::styled(format!("   {} ", t.glyph("branch")), fg(t, "dim")),
            Span::styled(m.branch.clone(), fg(t, "fg")),
            Span::styled(format!("   {}", t.text_with("mission.clock", &|k| var(t, m, k))), fg(t, "accent2")),
        ]),
        "mode" => none(match n.opt("style") {
            Some("vim") => vec![Span::styled(format!("-- {} -- ", mode(t, m)), fg(t, "accent").add_modifier(Modifier::BOLD))],
            Some("badge") => vec![Span::styled(format!(" {} ", mode(t, m)), on(t, "bg", "accent").add_modifier(Modifier::BOLD)), Span::raw(" ")],
            _ => vec![Span::styled(format!(" {} ", mode(t, m)), fg(t, "accent").add_modifier(Modifier::BOLD)), Span::raw("  ")],
        }),
        "hints" => hint_spans(t, m, n.opt("style").unwrap_or("bar")),
        "context" => none(context_spans(t, m, n.num("width").unwrap_or(12) as usize)),
        _ => (vec![], vec![]),
    }
}

fn text_spans(t: &Theme, m: &Model, n: &Node) -> Vec<Span<'static>> {
    let Some(text) = n.arg.as_deref().and_then(|a| fill_in(t, m, a)) else { return vec![] };
    vec![Span::styled(if n.flag("caps") == Some(true) { t.title(&text) } else { text }, text_style(t, n))]
}

fn text_style(t: &Theme, n: &Node) -> Style {
    let mut st = Style::default().fg(n.opt("color").and_then(|c| t.paint(c)).unwrap_or(t.c("fg")).color());
    for (k, m) in [("bold", Modifier::BOLD), ("italic", Modifier::ITALIC), ("underline", Modifier::UNDERLINED)] {
        if n.flag(k) == Some(true) {
            st = st.add_modifier(m);
        }
    }
    st
}

/// Key hints in a style, and the key each span presses.
fn hint_spans(t: &Theme, m: &Model, style: &str) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let mut v = vec![];
    for (k, id) in &m.hints {
        let what = t.text(&format!("hint.{id}"));
        match style {
            "arcade" => {
                v.push(Span::styled(format!("{} ", k.to_uppercase()), fg(t, "accent2").add_modifier(Modifier::BOLD)));
                v.push(Span::styled(format!("{}   ", what.to_uppercase()), fg(t, "dim")));
            }
            "vim" => {
                v.push(Span::styled(k.replace("ctrl+", "^"), fg(t, "fg")));
                v.push(Span::styled(format!(" {what}  "), fg(t, "dim")));
            }
            "chips" => {
                v.push(Span::styled(format!(" {k} "), on(t, "bg", "dim").add_modifier(Modifier::BOLD)));
                v.push(Span::styled(format!(" {what}  "), fg(t, "dim")));
            }
            _ => {
                v.push(Span::styled(k.clone(), fg(t, "accent").add_modifier(Modifier::BOLD)));
                v.push(Span::styled(format!(" {what}   "), fg(t, "dim")));
            }
        }
    }
    (v, widgets::hint_acts(&m.hints))
}

fn context_spans(t: &Theme, m: &Model, width: usize) -> Vec<Span<'static>> {
    let Some(ctx) = m.selected_session().and_then(|s| s.context) else { return vec![] };
    let mut r = vec![Span::styled(format!("{} {} ", t.glyph("cpu"), t.text("status.context")), fg(t, "dim"))];
    r.extend(widgets::meter(t, ctx, width, if ctx > 0.75 { "warn" } else { "accent" }));
    r.push(Span::styled(format!(" {:>3.0}% ", ctx * 100.), fg(t, "fg")));
    r
}

/// Draws an inline piece on its own: on the first row, aligned.
fn inline(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer) {
    if n.kind == "text" && n.arg.as_deref().is_some_and(|a| a.contains('\n')) {
        let text = n.arg.as_deref().and_then(|a| fill_in(t, m, a)).unwrap_or_default();
        let text = if n.flag("caps") == Some(true) { t.title(&text) } else { text };
        let al = match align_of(n) {
            Some(TabAlign::Center) => Alignment::Center,
            Some(TabAlign::End) => Alignment::Right,
            _ => Alignment::Left,
        };
        Paragraph::new(text).style(text_style(t, n)).alignment(al).render(area, buf);
        return;
    }
    let (spans, acts) = spans(t, m, n);
    let line = Line::from(spans);
    let w = (line.width() as u16).min(area.width);
    let x = match align_of(n) {
        Some(TabAlign::Center) => area.x + (area.width - w) / 2,
        Some(TabAlign::End) => area.right() - w,
        _ => area.x,
    };
    let r = Rect { x, width: w, height: 1.min(area.height), ..area };
    m.hits.spans(r, &line, &acts);
    line.render(r, buf);
}

// ---- pieces with an area ------------------------------------------------------------

/// Draws piece `n` in `area` (inside its frame and padding).
pub fn draw(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    match n.kind.as_str() {
        "tabs" if area.height > 1 => {
            if layout_tabs(t) {
                tab_bar(t, m, area, BarLook { left: n.opt("side") != Some("right"), align: align_of(n), wish: tab_wish(n), fill_bg: false }, buf);
            }
        }
        "terminal" => terminal(t, m, n, area, buf),
        "editor" => editor(t, m, area, buf),
        "diagram" => diagram(t, m, n, area, buf),
        "screens" => screens(t, m, area, buf),
        "project" => super::sheet::draw(t, &m.project, &m.keymap, area, buf, &m.hits, m.anim()),
        "sessions" => {
            let mut lines = vec![];
            for (i, s) in m.sessions.iter().enumerate() {
                lines.extend(session_lines(t, s, area.width, i == m.selected, m.anim()));
                rows_hit(m, area, i as u16 * 2, 2, Act::Session(i));
            }
            Paragraph::new(lines).render(area, buf);
        }
        "crew" => crew(t, m, area, buf),
        "cards" => cards(t, m, area, buf),
        "worktrees" => {
            let mut lines = worktree_lines(t, m, area);
            if !m.radar.is_empty() && n.flag("radar") != Some(false) {
                lines.push(Line::from(""));
                lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("radar")), fg(t, "accent")), Span::styled(t.title(&t.text("worktrees.radar")), fg(t, "dim").add_modifier(Modifier::BOLD))]));
                radar_rows(t, m, area, &mut lines);
            }
            Paragraph::new(lines).render(area, buf);
        }
        "telemetry" => {
            let mut lines = worktree_lines(t, m, area);
            lines.push(Line::from(""));
            lines.push(Line::styled(t.title(&t.text("telemetry.alerts")), fg(t, "accent").add_modifier(Modifier::BOLD)));
            radar_rows(t, m, area, &mut lines);
            Paragraph::new(lines).render(area, buf);
        }
        "radar" => {
            let mut lines = vec![];
            radar_rows(t, m, area, &mut lines);
            Paragraph::new(lines).render(area, buf);
        }
        "worldmap" => worldmap(t, m, n, area, buf),
        "diagrams" => diagrams(t, m, area, buf),
        "status" => status(t, m, n, area, buf),
        "gauges" => {
            let gauge = |label: &str, n: usize, of: usize, c: &str| {
                let mut v = vec![Span::styled(format!("{:<10}", t.title(&t.text(label))), fg(t, "dim"))];
                v.extend(widgets::meter(t, if of == 0 { 0. } else { n as f32 / of as f32 }, 10, c));
                v.push(Span::styled(format!(" {n:>2}/{of:<2}  "), fg(t, "fg")));
                v
            };
            let total = m.sessions.len();
            let live = m.sessions.iter().filter(|s| s.state.live()).count();
            let mut row1 = gauge("gauges.working", m.working(), total, "accent2");
            row1.extend(gauge("gauges.needs", m.needs_you(), total, "accent"));
            let mut row2 = gauge("gauges.live", live, total, "ok");
            row2.extend(gauge("gauges.radar", m.radar.iter().filter(|r| r.conflict).count(), m.radar.len(), "err"));
            Paragraph::new(vec![Line::from(row1), Line::from(row2)]).render(area, buf);
        }
        "mascot" => {
            let slot = n.opt("slot").unwrap_or("mascot");
            let bubble = n.flag("bubble") != Some(false) && area.height > 2;
            let art_area = if bubble { Rect { height: area.height - 2, ..area } } else { area };
            widgets::art(t, slot, art_area, buf, m.anim());
            if bubble {
                // Orbit says what is going on.
                let var = |k: &str| var(t, m, k);
                let say = match (m.needs_you(), m.working()) {
                    (0, 0) => t.text("mascot.quiet"),
                    (0, w) => t.text_n("mascot.working", w, &var),
                    (n, _) => t.text_n("mascot.needs", n, &var),
                };
                let line = Line::from(vec![Span::styled("╰─ ", fg(t, "faint")), Span::styled(say, fg(t, if m.needs_you() > 0 { "warn" } else { "dim" }).add_modifier(Modifier::ITALIC))]);
                widgets::centered(line, Rect { y: area.bottom() - 2, height: 1, ..area }, buf);
            }
        }
        "art" => {
            widgets::art(t, n.arg.as_deref().unwrap_or("mascot"), area, buf, m.anim());
        }
        "banner" => {
            let text = n.opt("text").and_then(|s| fill_in(t, m, s)).unwrap_or_else(|| m.workspace.clone());
            widgets::banner(t, &text, area, buf, m.anim());
        }
        "ticker" => {
            fill(buf, area, t, "accent");
            let text: String = m.notices.iter().map(|(_, s)| format!("  {}  {}", t.glyph("star"), t.title(s))).collect();
            let speed = n.num("speed").unwrap_or(8) as f64;
            let shift = (m.anim() * speed) as usize % text.chars().count().max(1);
            let looped: String = text.chars().chain(text.chars()).skip(shift).take(area.width as usize).collect();
            Line::from(vec![Span::styled(looped, on(t, "fg", "accent").add_modifier(Modifier::BOLD))]).render(area, buf);
        }
        "rule" => {
            let ch = n.opt("char").map(str::to_string).unwrap_or_else(|| if t.icons == Icons::Ascii { "-".into() } else { "─".into() });
            let w = ch.width().max(1);
            text_at(buf, area, area.x, ch.repeat(area.width as usize / w), fg(t, "faint"));
            if n.flag("notice") == Some(true)
                && let Some((lvl, text)) = m.notices.iter().find(|(l, _)| matches!(l, Level::Warn | Level::Err))
            {
                let err = *lvl == Level::Err;
                let s = format!(" {} {} ", t.text(if err { "rule.err" } else { "rule.warn" }), text);
                let w = s.width() as u16;
                if area.width > w + 4 {
                    text_at(buf, area, area.right() - w - 2, &s, fg(t, if err { "err" } else { "warn" }));
                }
            }
        }
        "blank" => {}
        _ if find(&n.kind).is_some_and(|p| p.inline) => inline(t, m, n, area, buf),
        _ => {}
    }
}

/// Rows `from..from + n` of `area` (as far as they are in it) do `act`.
fn rows_hit(m: &Model, area: Rect, from: u16, n: u16, act: Act) {
    let y = area.y.saturating_add(from);
    if y < area.bottom() {
        m.hits.add(Rect { y, height: n.min(area.bottom() - y), ..area }, act);
    }
}

/// A line per worktree, each one clickable; the picked one stands out.
fn worktree_lines(t: &Theme, m: &Model, area: Rect) -> Vec<Line<'static>> {
    m.worktrees
        .iter()
        .enumerate()
        .map(|(i, w)| {
            rows_hit(m, area, i as u16, 1, Act::Worktree(i));
            let l = worktree_line(t, w);
            if m.sel_worktree == Some(i) { l.style(on(t, "fg", "selection")) } else { l }
        })
        .collect()
}

/// The radar's lines after `lines`, each pair clickable.
fn radar_rows(t: &Theme, m: &Model, area: Rect, lines: &mut Vec<Line<'static>>) {
    for (i, r) in m.radar.iter().enumerate() {
        rows_hit(m, area, lines.len() as u16, 2, Act::Radar(i));
        let c = if r.conflict { "err" } else { "warn" };
        let what = t.text(if r.conflict { "radar.conflict" } else { "radar.overlap" });
        lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph(if r.conflict { "err" } else { "warn" })), fg(t, c)), Span::styled(format!("{} {} {}", r.a, if t.icons == Icons::Ascii { "<>" } else { "⇄" }, r.b), fg(t, "fg"))]));
        lines.push(Line::from(vec![Span::raw("  "), Span::styled(cut(&r.file, (area.width as usize).saturating_sub(12)), fg(t, "dim")), Span::styled(format!(" {what}"), fg(t, c))]));
    }
}

fn diagrams(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let mut lines = vec![];
    for (i, (name, tag)) in m.diagrams.iter().enumerate() {
        let sel = i == m.sel_diagram;
        rows_hit(m, area, i as u16, 1, Act::Diagram(i));
        let pad = (area.width as usize).saturating_sub(name.width() + tag.width() + 4);
        lines.push(
            Line::from(vec![
                Span::styled(format!("{} ", t.glyph("diagram")), fg(t, if sel { "accent" } else { "dim" })),
                Span::styled(name.clone(), if sel { fg(t, "fg").add_modifier(Modifier::BOLD) } else { fg(t, "fg") }),
                Span::raw(" ".repeat(pad)),
                Span::styled(format!("{tag} "), fg(t, "faint")),
            ])
            .style(if sel { on(t, "fg", "selection") } else { Style::default() }),
        );
    }
    lines.push(Line::from(""));
    rows_hit(m, area, lines.len() as u16, 1, Act::Run("diagram".into()));
    lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("plus")), fg(t, "ok")), Span::styled(t.text("diagrams.new"), fg(t, "dim")), Span::styled(format!("  {}", t.text("diagrams.new_key")), fg(t, "faint"))]));
    Paragraph::new(lines).render(area, buf);
}

/// The selected session's screen.
fn terminal(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer) {
    fill(buf, area, t, "bg");
    if let Some(c) = m.chat.as_ref().filter(|_| m.chat_on() && n.flag("chat") != Some(false)) {
        let first = |a: &str| m.keymap.labels(a).into_iter().next().unwrap_or_default();
        let words = super::chat::Words { t, answer: (first("chat.allow"), first("chat.deny")), stop: (first("leave"), first("interrupt")) };
        super::chat::draw(&words, c, area, buf, &m.hits, &m.cursor, m.inside && m.focus == super::model::Focus::Chat, m.anim());
        return;
    }
    m.hits.add(area, Act::Pane);
    if m.live {
        m.term_area.set(area);
        match &m.term_frame {
            Some(f) => frame(f, area, buf, m.inside && m.focus == super::model::Focus::Agent, m),
            None => pane_note(t, m, area, buf),
        }
        return;
    }
    let mut p = Paragraph::new(widgets::ansi_lines(t, &m.term)).style(on(t, "fg", "bg"));
    if n.flag("wrap") == Some(true) {
        p = p.wrap(Wrap { trim: false });
    }
    p.render(area.inner(Margin { horizontal: 1, vertical: 0 }), buf);
    // The agent's cursor.
    if n.flag("cursor") == Some(false) {
        return;
    }
    let row = area.y + m.term.len() as u16 + 1;
    if row < area.y + area.height
        && let Some(c) = buf.cell_mut((area.x + 1, row))
    {
        let blink = ((m.anim() * 2.) as u64).is_multiple_of(2);
        if blink {
            c.set_symbol("█").set_fg(t.c("accent").color());
        }
    }
}

/// A program's screen (an agent's, Neovim's) as its terminal drew it,
/// cell for cell; the cursor goes to the real terminal when `focused`.
fn frame(f: &cosmo_core::vt::Frame, area: Rect, buf: &mut Buffer, focused: bool, m: &Model) {
    let rgb = |c: cosmo_core::vt::Rgb| ratatui::style::Color::Rgb(c.0, c.1, c.2);
    for (r, row) in f.rows.iter().enumerate().take(area.height as usize) {
        let y = area.y + r as u16;
        let mut skip = false;
        for (c, cell) in row.iter().enumerate().take(area.width as usize) {
            let x = area.x + c as u16;
            let Some(out) = buf.cell_mut((x, y)) else { continue };
            if skip {
                // The second column of a wide character.
                skip = false;
                out.set_symbol("");
                continue;
            }
            let mut style = Style::default().fg(rgb(cell.fg));
            if let Some(bg) = cell.bg {
                style = style.bg(rgb(bg));
            } else {
                style = style.bg(rgb(f.bg));
            }
            let mut md = Modifier::empty();
            for (on, flag) in [(cell.bold, Modifier::BOLD), (cell.italic, Modifier::ITALIC), (cell.faint, Modifier::DIM), (cell.underline.is_some(), Modifier::UNDERLINED), (cell.strike, Modifier::CROSSED_OUT)] {
                if on {
                    md |= flag;
                }
            }
            style = style.add_modifier(md);
            let text = if cell.text.is_empty() { " " } else { cell.text.as_str() };
            if cell.wide && c + 1 >= area.width as usize {
                // A wide character cut by the edge: a space in its place.
                out.set_symbol(" ").set_style(style);
                continue;
            }
            out.set_symbol(text).set_style(style);
            skip = cell.wide;
        }
    }
    if focused
        && let Some(cur) = f.cursor
        && cur.col < area.width
        && cur.row < area.height
    {
        m.cursor.set(Some((area.x + cur.col, area.y + cur.row)));
        use super::cursor::Shape;
        let shape = match cur.shape {
            cosmo_core::vt::CursorShape::Bar => Shape::Bar,
            cosmo_core::vt::CursorShape::Underline => Shape::Underline,
            _ => Shape::Block,
        };
        m.program_cursor.set(Some((shape, cur.blinking)));
    }
}

/// What a pane says when it has no program to show.
fn pane_note(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let Some((title, lines)) = &m.pane_note else { return };
    let inner = area.inner(Margin { horizontal: 2, vertical: 1 });
    let mut out = vec![Line::styled(title.clone(), fg(t, "fg").add_modifier(Modifier::BOLD)), Line::from("")];
    out.extend(lines.iter().map(|l| Line::styled(l.clone(), fg(t, "dim"))));
    Paragraph::new(out).wrap(Wrap { trim: false }).render(inner, buf);
}

/// Neovim's screen. Here a made-up one (line numbers, the cursor line, a
/// status line); the app draws Neovim's own frame.
fn editor(t: &Theme, m: &Model, inner: Rect, buf: &mut Buffer) {
    if m.live {
        fill(buf, inner, t, "bg");
        m.hits.add(inner, Act::Pane);
        m.code_area.set(inner);
        match &m.code_frame {
            Some(f) => frame(f, inner, buf, m.inside && m.focus == super::model::Focus::Editor, m),
            None => pane_note(t, m, inner, buf),
        }
        return;
    }
    if inner.height < 3 || inner.width < 8 {
        return;
    }
    let branch = code_branch(m);
    m.hits.add(inner, Act::Pane);
    fill(buf, inner, t, "bg");
    let ansi = |i: usize| t.ansi[i].color();
    let rows = inner.height as usize - 2;
    let (cur_line, cur_col) = m.code_cursor;
    let code = widgets::ansi_lines(t, &m.code);
    for r in 0..rows {
        let y = inner.y + r as u16;
        let n = r + 1;
        let row = Rect { y, height: 1, ..inner };
        if n == cur_line {
            buf.set_style(row, Style::default().bg(t.c("raised").color()));
        }
        match code.get(r) {
            Some(line) => {
                let num = Span::styled(format!("{n:>4} "), if n == cur_line { fg(t, "accent2").add_modifier(Modifier::BOLD) } else { fg(t, "faint") });
                let mut spans = vec![num];
                spans.extend(line.spans.iter().cloned());
                Line::from(spans).render(row, buf);
            }
            None => {
                buf.set_string(inner.x, y, "~", Style::default().fg(ansi(4)));
            }
        }
    }
    // The cursor: a block on its cell.
    if cur_line >= 1 && cur_line <= rows {
        let (x, y) = (inner.x + 5 + cur_col as u16 - 1, inner.y + cur_line as u16 - 1);
        if let Some(c) = buf.cell_mut((x, y))
            && x < inner.right()
        {
            c.set_bg(t.c("fg").color()).set_fg(t.c("bg").color());
        }
    }
    // Status line and command line.
    let sy = inner.y + inner.height - 2;
    let status = Rect { y: sy, height: 1, ..inner };
    buf.set_style(status, on(t, "fg", "raised"));
    let left = Line::from(vec![
        Span::styled(format!(" {} ", t.text("editor.mode")), on(t, "bg", "accent").add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {} {} ", t.glyph("branch"), branch), on(t, "info", "surface")),
        Span::styled(format!(" {}", m.code_file), on(t, "fg", "raised")),
    ]);
    left.render(status, buf);
    let right = format!("rust  utf-8  {cur_line}:{cur_col}  Top ");
    let rw = right.width() as u16;
    if status.width > rw + 40 {
        buf.set_string(status.right() - rw, sy, &right, on(t, "dim", "raised"));
    }
    let lines = m.code.len();
    let bytes: usize = m.code.iter().map(|l| l.width() + 1).sum();
    buf.set_string(inner.x, sy + 1, format!("\"{}\" {lines}L, {bytes}B", m.code_file), fg(t, "dim"));
}

/// The open diagram: canvas, and an inspector for what is picked.
fn diagram(t: &Theme, m: &Model, n: &Node, inner: Rect, buf: &mut Buffer) {
    let Some(doc) = &m.doc else { return };
    let inspector = n.flag("inspector") != Some(false);
    let [canvas_area, side] = if inspector && inner.width > 90 { Layout::horizontal([Constraint::Min(0), Constraint::Length(28)]).areas(inner) } else { [inner, Rect::default()] };
    // In a panel, the canvas takes the padding on its left too.
    let framed = !matches!(n.opt("frame"), Some("off" | "none"));
    let canvas_area = if framed { Rect { x: canvas_area.x.saturating_sub(1), width: canvas_area.width + 1, ..canvas_area } } else { canvas_area };
    canvas::draw(t, doc, canvas_area, buf, m.anim());
    m.canvas.set(canvas_area);
    m.hits.add(canvas_area, Act::Canvas);
    super::ask::draw(t, m, canvas_area, buf);
    if side.width == 0 {
        return;
    }
    fill(buf, side, t, "surface");
    let mut lines = vec![Line::styled(t.title(&t.text("inspector.title")), fg(t, "dim").add_modifier(Modifier::BOLD)), Line::from("")];
    let kv = |k: &str, v: String| Line::from(vec![Span::styled(format!("{:<7}", t.text(k)), fg(t, "faint")), Span::styled(v, fg(t, "fg"))]);
    match &doc.pick {
        Pick::Node(id) => {
            if let Some(n) = doc.d.node(id) {
                lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("node")), fg(t, "accent")), Span::styled(n.label.clone(), fg(t, "fg").add_modifier(Modifier::BOLD))]));
                lines.push(kv("inspector.type", n.node_type.clone()));
                lines.push(kv("inspector.id", n.id.clone()));
                if let Some(p) = n.position {
                    lines.push(kv("inspector.at", format!("{:.0}, {:.0}", p.x, p.y)));
                }
                let (ins, outs) = (doc.d.edges.iter().filter(|e| e.target == n.id).count(), doc.d.edges.iter().filter(|e| e.source == n.id).count());
                lines.push(kv("inspector.edges", t.text_with("inspector.edges_count", &|k| match k {
                    "in" => Some(ins.to_string()),
                    "out" => Some(outs.to_string()),
                    _ => None,
                })));
            }
        }
        Pick::Edge(id) => {
            if let Some(e) = doc.d.edge(id) {
                lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("edge")), fg(t, "accent")), Span::styled(format!("{} → {}", e.source, e.target), fg(t, "fg").add_modifier(Modifier::BOLD))]));
                lines.push(kv("inspector.type", e.edge_type.clone()));
            }
        }
        Pick::None => lines.push(Line::styled(t.text("inspector.nothing"), fg(t, "faint"))),
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(t.title(&t.text("inspector.add")), fg(t, "dim").add_modifier(Modifier::BOLD)));
    let text_area = side.inner(Margin { horizontal: 1, vertical: 0 });
    for ty in doc.node_types().iter().take(6) {
        rows_hit(m, text_area, lines.len() as u16, 1, Act::AddNode(ty.to_string()));
        lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("plus")), fg(t, "ok")), Span::styled(cosmo_core::diagrams::size::type_name(ty).to_string(), fg(t, "dim"))]));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(t.title(&t.text("inspector.mouse")), fg(t, "dim").add_modifier(Modifier::BOLD)));
    for k in ["inspector.drag", "inspector.menu", "inspector.zoom", "inspector.zoom_keys"] {
        lines.push(Line::styled(t.text(k), fg(t, "faint")));
    }
    Paragraph::new(lines).render(text_area, buf);
}

fn screens(t: &Theme, m: &Model, inner: Rect, buf: &mut Buffer) {
    let mut lines = vec![Line::styled(t.text("screens.note"), fg(t, "dim")), Line::from("")];
    for (i, (name, title)) in m.screens.iter().enumerate() {
        let sel = i == m.sel_screen;
        rows_hit(m, inner, i as u16 + 2, 1, Act::Screen(i));
        if sel {
            // The open button, after the name columns.
            let x = inner.x + 3 + 24 + 12;
            if x + 10 <= inner.right() {
                m.hits.add(Rect { x, y: inner.y + i as u16 + 2, width: 10.min(inner.right() - x), height: 1 }, Act::Run(format!("screen {name}")));
            }
        }
        lines.push(
            Line::from(vec![
                Span::styled(format!(" {} ", t.glyph("screen")), fg(t, if sel { "accent" } else { "dim" })),
                Span::styled(format!("{title:<24}"), if sel { fg(t, "fg").add_modifier(Modifier::BOLD) } else { fg(t, "fg") }),
                Span::styled(format!("{name:<12}"), fg(t, "faint")),
                Span::styled(if sel { format!("{} {}", t.glyph("browser"), t.text("screens.open")) } else { String::new() }, fg(t, "accent")),
            ])
            .style(if sel { on(t, "fg", "selection") } else { Style::default() }),
        );
    }
    Paragraph::new(lines).render(inner, buf);
}

/// Numbered seats with their context gauge.
fn crew(t: &Theme, m: &Model, inner: Rect, buf: &mut Buffer) {
    let mut lines = vec![];
    for (i, s) in m.sessions.iter().enumerate() {
        let sel = i == m.selected;
        rows_hit(m, inner, i as u16 * 4, 3, Act::Session(i));
        let st = if sel { on(t, "fg", "selection") } else { Style::default() };
        lines.push(
            Line::from(vec![
                Span::styled(format!("{:02} ", i + 1), fg(t, if sel { "accent2" } else { "faint" }).add_modifier(Modifier::BOLD)),
                state_mark(t, s.state, m.anim()),
                Span::raw(" "),
                Span::styled(cut(&t.title(&s.title), (inner.width as usize).saturating_sub(6)), fg(t, "fg").add_modifier(if sel { Modifier::BOLD } else { Modifier::empty() })),
            ])
            .style(st),
        );
        let w = inner.width as usize;
        lines.push(Line::from(vec![Span::styled(format!("   {}", cut(&t.title(&s.agent), w.saturating_sub(16))), fg(t, "dim")), Span::styled(" · ", fg(t, "faint")), Span::styled(t.title(&state_label(t, s.state)), fg(t, s.state.look().1))]).style(st));
        let ctx = s.context.unwrap_or(0.);
        let mut g = vec![Span::styled(format!("   {} ", t.text("crew.context")), fg(t, "faint"))];
        g.extend(widgets::meter(t, ctx, w.saturating_sub(14).min(14), if ctx > 0.75 { "warn" } else { "accent" }));
        g.push(Span::styled(format!(" {:>3.0}%", ctx * 100.), fg(t, "dim")));
        lines.push(Line::from(g).style(st));
        lines.push(Line::from(""));
    }
    Paragraph::new(lines).render(inner, buf);
}

/// Player select: one card per session.
fn cards(t: &Theme, m: &Model, cards: Rect, buf: &mut Buffer) {
    let n = m.sessions.len().max(1) as u16;
    let cw = (cards.width.saturating_sub(2) / n).clamp(20, 30);
    for (i, s) in m.sessions.iter().enumerate() {
        let x = cards.x + 1 + i as u16 * cw;
        if x + cw > cards.right() {
            break;
        }
        let r = Rect { x, y: cards.y, width: cw - 1, height: cards.height };
        m.hits.add(r, Act::Session(i));
        let sel = i == m.selected;
        let blink = ((m.anim() * 2.) as u64).is_multiple_of(2);
        let border = if sel && blink { "accent" } else if sel { "accent2" } else { "border" };
        let b = ratatui::widgets::Block::default().borders(ratatui::widgets::Borders::ALL).border_set(t.border().set()).border_style(fg(t, border)).style(on(t, "fg", if sel { "raised" } else { "surface" }));
        let inner = b.inner(r).inner(Margin { horizontal: 1, vertical: 0 });
        b.render(r, buf);
        let hp = 1. - s.context.unwrap_or(0.);
        let mut bar = vec![Span::styled(format!("{} ", t.text("cards.hp")), fg(t, "dim"))];
        bar.extend(widgets::meter(t, hp, (inner.width as usize).saturating_sub(4).min(12), if hp < 0.3 { "err" } else { "ok" }));
        let player = t.text_with("cards.player", &|k| if k == "n" { Some((i + 1).to_string()) } else { None });
        let lines = vec![
            Line::from(vec![Span::styled(format!("{player} "), fg(t, "accent").add_modifier(Modifier::BOLD)), state_mark(t, s.state, m.anim()), Span::styled(format!(" {}", t.title(&state_label(t, s.state))), fg(t, s.state.look().1))]),
            Line::styled(cut(&s.title, inner.width as usize), fg(t, "fg").add_modifier(Modifier::BOLD)),
            Line::styled(cut(&t.title(&s.agent), inner.width as usize), fg(t, "accent2")),
            Line::from(bar),
            Line::from(vec![Span::styled(format!("{} ", t.text("cards.score")), fg(t, "dim")), Span::styled(format!("{:04}", s.turns * 100), fg(t, "warn"))]),
        ];
        Paragraph::new(lines).render(inner, buf);
    }
}

/// The main checkout, then each worktree as a level.
fn worldmap(t: &Theme, m: &Model, n: &Node, inner: Rect, buf: &mut Buffer) {
    let mut lines = vec![];
    for (i, w) in m.worktrees.iter().enumerate() {
        let (mark, c) = match w.radar {
            Some((true, _)) => ("worldmap.mark_conflict", "err"),
            Some((false, _)) => ("worldmap.mark_overlap", "warn"),
            None if w.is_main => ("worldmap.mark_main", "accent2"),
            None => ("worldmap.mark", "ok"),
        };
        if i > 0 {
            lines.push(Line::styled(format!("  {}", t.text("worldmap.link")), fg(t, "faint")));
        }
        rows_hit(m, inner, lines.len() as u16, 1, Act::Worktree(i));
        let mut l = vec![Span::styled(format!(" {} ", t.text(mark)), fg(t, c).add_modifier(Modifier::BOLD)), Span::styled(t.title(&w.branch), fg(t, "fg"))];
        if w.ahead > 0 {
            l.push(Span::styled(format!(" +{}", w.ahead), fg(t, "ok")));
        }
        if let Some((conflict, _)) = w.radar {
            l.push(Span::styled(format!(" {}", t.text(if conflict { "worldmap.conflict" } else { "worldmap.overlap" })), fg(t, c)));
        }
        lines.push(Line::from(l));
    }
    let h = lines.len() as u16;
    Paragraph::new(lines).render(inner, buf);
    if n.flag("art") != Some(false) && inner.height > h + 12 {
        widgets::art(t, "mascot", Rect { y: inner.y + h + 1, height: inner.height - h - 1, ..inner }, buf, m.anim());
    }
}

/// The mode, key hints and context, in one of three looks.
fn status(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer) {
    let context = n.flag("context") != Some(false);
    match n.opt("style").unwrap_or("bar") {
        "arcade" => {
            // Insert coin.
            fill(buf, area, t, "bg");
            let blink = ((m.anim() * 1.5) as u64).is_multiple_of(2);
            let press = t.text("status.press_start");
            let mut v = vec![Span::styled(if blink { format!(" ▶ {press} ") } else { format!("   {press} ") }, fg(t, "accent").add_modifier(Modifier::BOLD)), Span::raw("  ")];
            let (h, a) = hint_spans(t, m, "arcade");
            v.extend(h);
            let mut acts = vec![None, None];
            acts.extend(a);
            let line = Line::from(v);
            m.hits.spans(area, &line, &acts);
            line.render(area, buf);
        }
        "vim" => {
            let mut v = vec![Span::styled(format!("-- {} -- ", mode(t, m)), fg(t, "accent").add_modifier(Modifier::BOLD))];
            let (h, a) = hint_spans(t, m, "vim");
            v.extend(h);
            let mut acts = vec![None];
            acts.extend(a);
            let line = Line::from(v);
            m.hits.spans(area, &line, &acts);
            line.render(area, buf);
            if !context {
                return;
            }
            let ctx = m.selected_session().and_then(|s| s.context).unwrap_or(0.);
            let (a, b) = t.meter(ctx, 10);
            let right = t.text_with("status.vim_right", &|k| match k {
                "meter" => Some(format!("{a}{b}")),
                "ctx" => Some(format!("{:.0}", ctx * 100.)),
                k => var(t, m, k),
            });
            if area.width as usize > right.width() + 70 {
                text_at(buf, area, area.right() - right.width() as u16, &right, fg(t, "dim"));
            }
        }
        _ => {
            fill(buf, area, t, "surface");
            // Blocks of colour fill the whole height of a line, which some
            // terminals make tall: by default the letters carry the colour.
            let chips = n.flag("chips") == Some(true);
            let badge = if chips { on(t, "bg", "accent") } else { fg(t, "accent") };
            let mut v = vec![Span::styled(format!(" {} ", mode(t, m)), badge.add_modifier(Modifier::BOLD)), Span::raw(if chips { " " } else { "  " })];
            let (h, a) = hint_spans(t, m, if chips { "chips" } else { "bar" });
            v.extend(h);
            let mut acts = vec![None, None];
            acts.extend(a);
            let line = Line::from(v);
            m.hits.spans(area, &line, &acts);
            line.render(area, buf);
            if context && m.tab == Tab::Sessions {
                let line = Line::from(context_spans(t, m, 12));
                let w = line.width() as u16;
                if w > 0 && area.width > w + 60 {
                    line.render(Rect { x: area.right() - w, width: w, ..area }, buf);
                }
            }
        }
    }
}

/// Text on `row`'s line from column `x`, when the row is on screen.
fn text_at(buf: &mut Buffer, row: Rect, x: u16, s: impl AsRef<str>, style: Style) {
    if row.height == 0 || x >= row.right() {
        return;
    }
    buf.set_stringn(x, row.y, s, (row.right() - x) as usize, style);
}
