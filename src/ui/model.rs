//! What a screen shows, gathered once per frame: the layouts draw from
//! this and never ask the engine themselves. [`Model::demo`] fills it with
//! made-up data for previews.

use crate::core::diagram::Doc;
pub use crate::core::diagram::Pick;
use super::mouse::Hits;
use crate::theme::Theme;
use crate::theme::color::Rgb;
use cosmo_core::diagrams::Kind;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Queued,
    Working,
    Waiting,
    WaitingAgent,
    Idle,
    Done,
    Failed,
    Stopped,
}

impl State {
    pub fn from_run(s: cosmo_core::orchestrator::RunState) -> State {
        use cosmo_core::orchestrator::RunState as R;
        match s {
            R::Queued => State::Queued,
            R::Working => State::Working,
            R::Waiting => State::Waiting,
            R::WaitingOnAgent => State::WaitingAgent,
            R::Idle => State::Idle,
            R::Done => State::Done,
            R::Failed => State::Failed,
            R::Stopped => State::Stopped,
        }
    }

    /// The glyph name ([`crate::theme::GLYPHS`]) and palette colour.
    pub fn look(self) -> (&'static str, &'static str) {
        match self {
            State::Queued => ("queued", "dim"),
            State::Working => ("working", "accent"),
            State::Waiting => ("waiting", "warn"),
            State::WaitingAgent => ("waiting_agent", "info"),
            State::Idle => ("idle", "dim"),
            State::Done => ("done", "ok"),
            State::Failed => ("failed", "err"),
            State::Stopped => ("stopped", "faint"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            State::Queued => "queued",
            State::Working => "working",
            State::Waiting => "needs you",
            State::WaitingAgent => "waiting",
            State::Idle => "idle",
            State::Done => "done",
            State::Failed => "failed",
            State::Stopped => "stopped",
        }
    }

    pub fn live(self) -> bool {
        matches!(self, State::Queued | State::Working | State::Waiting | State::WaitingAgent | State::Idle)
    }
}

#[derive(Clone, Debug)]
pub struct SessionRow {
    pub id: String,
    pub title: String,
    pub agent: String,
    pub state: State,
    pub branch: Option<String>,
    /// How full the agent's context is (0..1), when known.
    pub context: Option<f32>,
    pub turns: u32,
    pub last: String,
    pub unseen: bool,
}

#[derive(Clone, Debug)]
pub struct WorktreeRow {
    pub branch: String,
    pub is_main: bool,
    pub ahead: u32,
    pub behind: u32,
    pub dirty: u32,
    /// Radar: (merge would conflict, files shared with others).
    pub radar: Option<(bool, usize)>,
}

#[derive(Clone, Debug)]
pub struct RadarRow {
    pub a: String,
    pub b: String,
    pub file: String,
    pub conflict: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Sessions,
    /// Neovim, in the selected session's checkout.
    Code,
    Diagrams,
    Screens,
    /// The design: Plan (Manifest, Intent, Requirements, the design steps,
    /// Tasks), API contracts, memory, skills and notes.
    Project,
}

/// A question: a title, lines, and the keys that answer it.
#[derive(Clone, Debug)]
pub struct Modal {
    pub title: String,
    pub lines: Vec<Line<'static>>,
    /// (key, what it does, a danger?)
    pub answers: Vec<(String, String, bool)>,
}

/// A list to pick from: a right click's menu, the theme picker, help.
#[derive(Clone, Debug)]
pub struct Menu {
    pub title: String,
    pub items: Vec<MenuItem>,
    pub sel: usize,
    /// Opens where the right click was; None: in the middle.
    pub at: Option<(u16, u16)>,
    pub footer: Vec<Line<'static>>,
    /// A theme picker: the theme in use when it opened (Esc goes back).
    pub revert: Option<String>,
    /// A long list: typing narrows it to the items with those words
    /// (`items` are the ones shown, `all` every one).
    pub query: Option<String>,
    pub all: Vec<MenuItem>,
    /// A tree: `all` is every node (in order, each with its depth), the
    /// shown `items` those whose every branch is open; `shown` says where
    /// each is in `all`.
    pub tree: bool,
    pub shown: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub detail: String,
    /// Its key while the menu is open.
    pub key: Option<char>,
    pub run: Run,
    /// Colours shown beside it (a theme's palette).
    pub swatch: Vec<Rgb>,
    pub danger: bool,
    /// In a tree: what the node is (kept when the tree is built again),
    /// how deep, whether it is a branch (open or not), and the lines
    /// drawn before it.
    pub id: String,
    pub depth: u8,
    pub fold: Option<bool>,
    pub guide: String,
}

/// What picking a menu item does.
#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    Command(String),
    Session(usize),
    Theme(String),
    /// A keymap action, as if its key was pressed ("diagram.connect").
    Action(String),
    /// Puts the text on the command line to finish.
    Type(String),
    /// The app's own action for a list's item ("resume 3").
    Do(String),
    /// A tree's branch: opens or closes it.
    Fold,
    /// A choice in a tree: the app's action, and the menu stays open.
    Set(String),
}

impl MenuItem {
    pub fn new(label: impl Into<String>, detail: impl Into<String>, key: Option<char>, run: Run) -> MenuItem {
        MenuItem { label: label.into(), detail: detail.into(), key, run, swatch: vec![], danger: false, id: String::new(), depth: 0, fold: None, guide: String::new() }
    }

    /// A node of a tree: `fold` Some for a branch (open or not).
    pub fn node(id: impl Into<String>, depth: u8, fold: Option<bool>, item: MenuItem) -> MenuItem {
        MenuItem { id: id.into(), depth, fold, ..item }
    }
}

impl Menu {
    pub fn new(title: impl Into<String>, items: Vec<MenuItem>, at: Option<(u16, u16)>) -> Menu {
        Menu { title: title.into(), items, sel: 0, at, footer: vec![], revert: None, query: None, all: vec![], tree: false, shown: vec![] }
    }

    /// A tree: branches open and close (`l`/`h`, enter or a click on one
    /// without an action of its own); `nodes` in order, each with its depth.
    pub fn tree(title: impl Into<String>, nodes: Vec<MenuItem>, at: Option<(u16, u16)>, ascii: bool) -> Menu {
        let mut m = Menu { tree: true, all: nodes, ..Menu::new(title, vec![], at) };
        m.relayout(ascii);
        m
    }

    /// The nodes shown (every branch they are in open), with the lines
    /// that join them; the selected node stays selected.
    pub fn relayout(&mut self, ascii: bool) {
        let keep = self.items.get(self.sel).map(|i| i.id.clone());
        let n = self.all.len();
        // Whether a node has a sibling after it.
        let more: Vec<bool> = (0..n)
            .map(|i| {
                let d = self.all[i].depth;
                self.all[i + 1..].iter().find(|x| x.depth <= d).is_some_and(|x| x.depth == d)
            })
            .collect();
        let (bar, tee, end) = if ascii { ("|  ", "|- ", "`- ") } else { ("│  ", "├─ ", "└─ ") };
        self.shown.clear();
        self.items.clear();
        // The open state and "more after it" of the branches above.
        let mut above: Vec<(bool, bool)> = vec![];
        for i in 0..n {
            let d = self.all[i].depth as usize;
            above.truncate(d);
            if above.len() == d && above.iter().all(|(open, _)| *open) {
                // Under the branch's name, not its mark.
                let mut guide = if d > 0 { "  ".to_string() } else { String::new() };
                for (_, more) in above.iter().skip(1) {
                    guide.push_str(if *more { bar } else { "   " });
                }
                if d > 0 {
                    guide.push_str(if more[i] { tee } else { end });
                }
                self.shown.push(i);
                self.items.push(MenuItem { guide, ..self.all[i].clone() });
            }
            above.push((self.all[i].fold.unwrap_or(true), more[i]));
        }
        self.sel = keep.and_then(|id| self.items.iter().position(|it| it.id == id)).unwrap_or(self.sel).min(self.items.len().saturating_sub(1));
    }

    /// Opens or closes the branch shown at `i`; false: not a branch.
    pub fn set_fold(&mut self, i: usize, open: bool, ascii: bool) -> bool {
        let Some(&n) = self.shown.get(i) else { return false };
        let Some(was) = self.all[n].fold else { return false };
        if was != open {
            self.all[n].fold = Some(open);
            self.relayout(ascii);
        }
        true
    }

    /// The branch the node shown at `i` is in (where it is shown).
    pub fn parent(&self, i: usize) -> Option<usize> {
        let d = self.items.get(i)?.depth;
        (0..i).rev().find(|&j| self.items[j].depth < d)
    }

    /// The same tree built again (other details): the branches open and
    /// the node selected as they were.
    pub fn keep_from(&mut self, old: &Menu, ascii: bool) {
        for n in &mut self.all {
            if let Some(o) = old.all.iter().find(|o| o.id == n.id && o.fold.is_some()) {
                n.fold = o.fold.or(n.fold);
            }
        }
        self.items = old.items.clone();
        self.sel = old.sel;
        self.relayout(ascii);
    }

    /// Selects the node with this id, if it is shown.
    pub fn select(&mut self, id: &str) {
        if let Some(i) = self.items.iter().position(|it| it.id == id) {
            self.sel = i;
        }
    }

    /// Opens or closes the node with this id.
    pub fn fold_id(&mut self, id: &str, open: bool, ascii: bool) {
        if let Some(n) = self.all.iter_mut().find(|n| n.id == id && n.fold.is_some()) {
            n.fold = Some(open);
        }
        self.relayout(ascii);
    }

    /// A list to search by typing (arrows move, Enter picks).
    pub fn searchable(title: impl Into<String>, items: Vec<MenuItem>, t: &Theme) -> Menu {
        let mut m = Menu { query: Some(String::new()), all: items, ..Menu::new(title, vec![], None) };
        m.refilter(t);
        m
    }

    /// The items with every typed word in their label or detail.
    pub fn refilter(&mut self, t: &Theme) {
        let Some(q) = &self.query else { return };
        let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
        self.items = self.all.iter().filter(|it| {
            let hay = format!("{} {}", it.label, it.detail).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        }).cloned().collect();
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
        let dim = Style::default().fg(t.c("dim").color());
        let shown = if q.is_empty() { t.text("menu.search") } else { format!("/ {q}▏") };
        self.footer = vec![Line::styled(format!("{shown}   {}/{}", self.items.len(), self.all.len()), dim)];
    }

    /// Every theme, built-in and yours, with its colours; moving through
    /// it shows each one.
    pub fn themes(current: &Theme) -> Menu {
        let t = current;
        let mut items = vec![];
        let mut sel = 0;
        for (id, yours) in crate::theme::available() {
            let Ok(th) = Theme::load(&id) else {
                items.push(MenuItem { danger: true, ..MenuItem::new(id.clone(), t.text("menu.themes_unreadable"), None, Run::Theme(id)) });
                continue;
            };
            if id == current.id {
                sel = items.len();
            }
            let n = th.warnings.len();
            let warn = if n == 0 { String::new() } else { format!(" · {}", t.text_with("menu.themes_warnings", &|k| (k == "n").then(|| n.to_string()))) };
            let mut it = MenuItem::new(th.name.clone(), format!("{id} · {} · {}{warn}", th.layout, t.text(if yours { "menu.themes_yours" } else { "menu.themes_builtin" })), None, Run::Theme(id));
            it.swatch = ["bg", "surface", "accent", "accent2", "ok", "warn", "err", "info"].iter().map(|c| th.c(c)).collect();
            items.push(it);
        }
        items.push(MenuItem::new(t.text("menu.new_theme"), t.text("menu.new_theme_about"), Some('n'), Run::Type("theme new ".into())));
        let dim = Style::default().fg(current.c("dim").color());
        let dir = crate::theme::user::pretty(&crate::paths::themes_dir());
        let footer = vec![Line::styled(t.text_with("menu.themes_folder", &|k| (k == "dir").then(|| dir.clone())), dim), Line::styled(t.text("menu.themes_note"), dim)];
        Menu { sel, footer, revert: Some(current.id.clone()), ..Menu::new(t.text("menu.themes"), items, None) }
    }

    /// Every command; picking one puts it on the command line.
    pub fn help(t: &Theme, aliases: &std::collections::HashMap<String, String>) -> Menu {
        let items = crate::core::commands::COMMANDS
            .iter()
            .map(|c| {
                let alias = if c.aliases.is_empty() { String::new() } else { format!(" ({})", c.aliases.join(", ")) };
                MenuItem::new(format!(":{} {}", c.name, c.usage).trim_end().to_string(), format!("{}{alias}", c.summary), None, Run::Type(format!("{} ", c.name)))
            })
            .collect();
        let mut items: Vec<MenuItem> = items;
        let mut mine: Vec<_> = aliases.iter().collect();
        mine.sort();
        for (name, run) in mine {
            items.push(MenuItem::new(format!(":{name}"), format!("yours: :{run}"), None, Run::Type(format!("{name} "))));
        }
        Menu::new(t.text("menu.commands"), items, None)
    }
}

impl Model {
    /// Shows a message for a few seconds.
    pub fn say(&mut self, level: Level, text: impl Into<String>) {
        self.toast = Some((level, text.into(), self.secs + 4.));
    }

    /// A right click on session `i`.
    pub fn session_menu(&self, t: &Theme, i: usize, at: (u16, u16)) -> Menu {
        let live = self.sessions.get(i).is_some_and(|s| s.state.live());
        let item = |k: &str, key: char, run: &str| MenuItem::new(t.text(&format!("menu.{k}")), t.text(&format!("menu.{k}_about")), Some(key), Run::Command(run.into()));
        let typed = |k: &str, key: char, line: &str| MenuItem { run: Run::Type(line.into()), ..item(k, key, "") };
        let mut items = vec![item("open_code", 'e', "edit")];
        if live {
            items.push(typed("memo", 'm', "memo "));
            items.push(MenuItem { danger: true, ..item("fire", 'f', "fire") });
        } else {
            items.push(item("rehire", 'r', "rehire"));
        }
        items.push(typed("rename", 'n', "rename "));
        items.push(typed("handoff", 'h', "handoff "));
        items.push(item("restart", 'R', "restart"));
        if !live {
            items.push(MenuItem { danger: true, ..item("remove", 'x', "remove") });
        }
        items.push(item("standup", 's', "standup"));
        Menu::new(self.sessions.get(i).map(|s| s.title.clone()).unwrap_or_default(), items, Some(at))
    }

    /// A right click on a diagram's box.
    pub fn node_menu(&self, t: &Theme, at: (u16, u16)) -> Menu {
        let item = |k: &str, action: &str| {
            let key = self.keymap.labels(&format!("diagram.{action}")).into_iter().next().and_then(|l| (l.chars().count() == 1).then(|| l.chars().next()).flatten());
            MenuItem::new(t.text(&format!("menu.{k}")), t.text(&format!("menu.{k}_about")), key, Run::Action(format!("diagram.{action}")))
        };
        let items = vec![item("connect", "connect"), item("change_type", "type"), item("arrange", "arrange"), MenuItem { danger: true, ..item("delete", "delete") }];
        Menu::new(t.text("menu.box"), items, Some(at))
    }

    /// A right click on a screen.
    /// A right click on a worktree.
    pub fn worktree_menu(&self, t: &Theme, i: usize, at: (u16, u16)) -> Menu {
        let w = self.worktrees.get(i);
        let item = |k: &str, key: char, run: Run| MenuItem::new(t.text(&format!("menu.wt_{k}")), t.text(&format!("menu.wt_{k}_about")), Some(key), run);
        let mut items = vec![item("code", 'e', Run::Action("tab_code".into())), item("hire", 'n', Run::Action("hire".into())), item("changes", 'g', Run::Command("changes".into()))];
        if w.is_some_and(|w| !w.is_main) {
            items.push(MenuItem { danger: true, ..item("drop", 'x', Run::Command("drop-worktree".into())) });
        }
        Menu::new(w.map(|w| w.branch.clone()).unwrap_or_default(), items, Some(at))
    }

    pub fn screen_menu(&self, t: &Theme, i: usize, at: (u16, u16)) -> Menu {
        let name = self.screens.get(i).map(|s| s.0.clone()).unwrap_or_default();
        Menu::new(name.clone(), vec![MenuItem::new(t.text("menu.open_browser"), t.text("menu.open_browser_about"), Some('o'), Run::Command(format!("screen {name}")))], Some(at))
    }

    /// What every agent is doing; picking one selects it.
    pub fn standup(&self, t: &Theme) -> Menu {
        let items = self
            .sessions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut it = MenuItem::new(format!("{} {}", t.glyph(s.state.look().0), s.title), format!("{} · {} · {}", s.agent, super::pieces::state_label(t, s.state), s.last), None, Run::Session(i));
                it.danger = s.state == State::Failed;
                it
            })
            .collect();
        Menu::new(t.text("menu.standup"), items, None)
    }

    /// The layoff's question, listing who would be stopped.
    pub fn layoff_modal(&self, t: &crate::theme::Theme) -> Modal {
        let live: Vec<&SessionRow> = self.sessions.iter().filter(|s| s.state.live()).collect();
        let n = live.len();
        let mut lines = vec![Line::from(t.text_with("layoff.question", &|k| (k == "n").then(|| n.to_string()))), Line::from("")];
        for s in &live {
            let (g, c) = s.state.look();
            lines.push(Line::from(vec![
                Span::styled(format!("  {} ", t.glyph(g)), Style::default().fg(t.c(c).color())),
                Span::styled(format!("{:<28}", s.title), Style::default().fg(t.c("fg").color())),
                Span::styled(s.agent.clone(), Style::default().fg(t.c("dim").color())),
            ]));
        }
        lines.push(Line::from(""));
        lines.push(Line::styled(t.text("layoff.note"), Style::default().fg(t.c("dim").color())));
        let (yes, no) = self.keymap.answers();
        Modal { title: t.text("layoff.title"), lines, answers: vec![(yes, t.text("layoff.yes"), true), (no, t.text("layoff.no"), false)] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Err,
}

/// A command of the agent's own sent from the chat (`/status`, `/config`):
/// its answer may be a panel on its screen that takes every key, so the
/// screen shows until the agent is back at its prompt.
#[derive(Clone, Debug)]
pub struct Peek {
    pub run: String,
    /// The chat's entries when it was sent.
    pub seen: usize,
    pub at: std::time::Instant,
    /// The screen left its prompt since (a panel, a turn).
    pub left_prompt: bool,
}

pub struct Model {
    pub workspace: String,
    pub branch: String,
    pub clock: String,
    pub tab: Tab,
    pub sessions: Vec<SessionRow>,
    pub selected: usize,
    /// The selected session's screen.
    pub term: Vec<Line<'static>>,
    /// The editor's file, its name, and the cursor (line, column; from 1).
    pub code: Vec<Line<'static>>,
    pub code_file: String,
    pub code_cursor: (usize, usize),
    pub worktrees: Vec<WorktreeRow>,
    pub radar: Vec<RadarRow>,
    pub diagrams: Vec<(String, &'static str)>,
    pub screens: Vec<(String, String)>,
    pub notices: Vec<(Level, String)>,
    pub doc: Option<Doc>,
    /// Seconds since start (animations).
    pub secs: f64,
    /// The key hints for the tab: (keys, hint).
    pub hints: Vec<(String, String)>,
    /// What keys do (`config.toml`'s `[keys]`).
    pub keymap: crate::core::keymap::Keymap,
    /// The command line being typed (after `:`), when open.
    pub cmdline: Option<String>,
    /// The picked command in the list under it, and the word it was
    /// picked for (another word starts from the top again).
    pub complete_sel: usize,
    /// Tab leaves Neovim's Normal mode for the next tab (`normal_mode_tabs`).
    pub normal_tabs: bool,
    /// The open session as a chat (None: its terminal, or no session).
    pub chat: Option<super::chat::Chat>,
    /// Sessions shown as a chat (true) or as their terminal (false), as chosen.
    pub views: std::collections::HashMap<String, bool>,
    /// Messages being written to other sessions, kept while away.
    pub drafts: std::collections::HashMap<String, String>,
    /// A session showing its terminal because a command of the agent's own
    /// was sent from the chat; the chat comes back once its screen is at
    /// its prompt again, or it wrote to the chat.
    pub peek: Option<Peek>,
    pub complete_for: String,
    /// What the command line asks for instead of a command (a reply).
    pub prompt: Option<String>,
    /// What is typed is a secret (a token): shown as dots.
    pub secret: bool,
    /// The branch Neovim works on (the app knows; the preview guesses).
    pub code_branch: Option<String>,
    /// A question over everything (the layoff asks first).
    pub modal: Option<Modal>,
    /// Where the diagram canvas was last drawn (for the mouse).
    pub canvas: std::cell::Cell<ratatui::layout::Rect>,
    /// What the mouse can click in the last frame.
    pub hits: Hits,
    /// A right click's menu, the theme picker, help.
    pub menu: Option<Menu>,
    /// A message for a while: (level, text, until `secs`).
    pub toast: Option<(Level, String, f64)>,
    pub sel_diagram: usize,
    pub sel_screen: usize,
    /// A worktree picked in the list: the Code tab opens it.
    pub sel_worktree: Option<usize>,
    /// The app (not a preview): the panes show real programs.
    pub live: bool,
    /// The selected agent's screen, from its terminal (the app).
    pub term_frame: Option<cosmo_core::vt::Frame>,
    /// Neovim's screen (the app).
    pub code_frame: Option<cosmo_core::vt::Frame>,
    /// Where the agent's and Neovim's screens were last drawn: the app
    /// sizes their terminals to these.
    pub term_area: std::cell::Cell<ratatui::layout::Rect>,
    pub code_area: std::cell::Cell<ratatui::layout::Rect>,
    /// What the open tab's pane is: the program or chat that gets the
    /// keys once you are `inside` it.
    pub focus: Focus,
    /// The keys go into the pane (the chat, the agent's terminal, Neovim):
    /// Enter (or a click) went in, Esc or the prefix came out.
    /// Into the pane as soon as it takes keys (a session just hired: its
    /// chat, as in the app).
    pub enter_soon: bool,
    pub inside: bool,
    /// The panel the keys move in while outside (Sessions and Code tabs).
    pub panel: Panel,
    /// The panels the layout drew last frame: h / l go through these.
    pub panels: std::cell::Cell<u8>,
    /// Where the terminal's own cursor goes this frame (the focused pane's).
    pub cursor: std::cell::Cell<Option<(u16, u16)>>,
    /// The shape the focused pane's program asked for its cursor.
    pub program_cursor: std::cell::Cell<Option<(super::cursor::Shape, bool)>>,
    /// What a pane shows when it has no program: (title, lines).
    pub pane_note: Option<(String, Vec<String>)>,
    /// Nothing moves (`animations = false`).
    pub still: bool,
    /// The Project tab.
    pub project: super::sheet::Sheet,
    /// Settings, over everything while open.
    pub settings: Option<super::sheet::Sheet>,
    /// The bar under a diagram for asking an agent to change it.
    pub ask: super::ask::Ask,
    /// The default agent's name (a quick change is its job).
    pub ask_agent: String,
}

/// What the open tab's pane is: nothing that takes keys (Cosmo), or a
/// program or the chat, which get the keys while you are inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Cosmo,
    Agent,
    Editor,
    /// The session's chat: keys go to the box to write in.
    Chat,
    /// The bar under a diagram: keys go to what is asked of an agent.
    Ask,
}

/// A part of the Sessions and Code tabs the keys move in (outside the pane).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Sessions,
    Worktrees,
    /// The chat, the agent's terminal, Neovim: Enter goes in.
    Main,
}

impl Panel {
    pub const ALL: [Panel; 3] = [Panel::Sessions, Panel::Worktrees, Panel::Main];

    pub fn bit(self) -> u8 {
        1 << self as u8
    }
}

impl Model {
    pub fn selected_session(&self) -> Option<&SessionRow> {
        self.sessions.get(self.selected)
    }

    pub fn needs_you(&self) -> usize {
        self.sessions.iter().filter(|s| s.state == State::Waiting).count()
    }

    pub fn working(&self) -> usize {
        self.sessions.iter().filter(|s| s.state == State::Working).count()
    }

    /// Made-up data for previews and screenshots.
    pub fn demo(tab: Tab, secs: f64) -> Model {
        let s = |id: &str, title: &str, agent: &str, state: State, branch: Option<&str>, ctx: Option<f32>, turns: u32, last: &str| SessionRow {
            id: id.into(),
            title: title.into(),
            agent: agent.into(),
            state,
            branch: branch.map(str::to_string),
            context: ctx,
            turns,
            last: last.into(),
            unseen: false,
        };
        let sessions = vec![
            s("r1", "Fix login redirect loop", "Claude Code", State::Working, Some("fix-login"), Some(0.42), 7, "Running cargo test auth"),
            s("r2", "Dark mode for settings", "Codex", State::Waiting, Some("dark-mode"), Some(0.63), 4, "Allow edit of theme.rs?"),
            s("r3", "API docs for /orders", "Gemini", State::Idle, Some("orders-docs"), Some(0.18), 3, "Wrote docs/orders.md"),
            s("r4", "Refactor payment client", "OpenCode", State::Done, Some("payments"), Some(0.81), 12, "Done: 14 files, tests pass"),
            s("r5", "Flaky e2e on CI", "Claude Code", State::Failed, Some("ci-flake"), Some(0.35), 5, "Stopped on a usage limit"),
        ];
        let doc = Some({
            let mut d = Doc::blank(Kind::C4Container, "Checkout");
            d.d.nodes.clear();
            d.d.edges.clear();
            let add = |d: &mut Doc, t: &str, l: &str, c: i32, r: i32| d.add_node(t, l, c, r);
            let user = add(&mut d, "person", "Shopper", 4, 0);
            let web = add(&mut d, "container", "Web app", 4, 9);
            let api = add(&mut d, "container", "Orders API", 32, 9);
            let db = add(&mut d, "database", "Orders DB", 32, 19);
            let q = add(&mut d, "queue", "Events", 4, 19);
            let pay = add(&mut d, "external-system", "Payments", 60, 9);
            d.connect(&user, &web);
            d.connect(&web, &api);
            d.connect(&api, &db);
            d.connect(&api, &q);
            d.connect(&api, &pay);
            d.pick = crate::core::diagram::Pick::Node(api.clone());
            d.dirty = false;
            d
        });
        let mut m = Model {
            workspace: "den-proj".into(),
            branch: "main".into(),
            clock: "16:57".into(),
            tab,
            sessions,
            selected: 0,
            term: demo_term(),
            code: demo_code(),
            code_file: "src/auth/middleware.rs".into(),
            code_cursor: (9, 13),
            worktrees: vec![
                WorktreeRow { branch: "main".into(), is_main: true, ahead: 0, behind: 0, dirty: 0, radar: None },
                WorktreeRow { branch: "fix-login".into(), is_main: false, ahead: 2, behind: 0, dirty: 3, radar: Some((true, 1)) },
                WorktreeRow { branch: "dark-mode".into(), is_main: false, ahead: 1, behind: 1, dirty: 5, radar: Some((true, 1)) },
                WorktreeRow { branch: "orders-docs".into(), is_main: false, ahead: 1, behind: 0, dirty: 0, radar: Some((false, 2)) },
                WorktreeRow { branch: "payments".into(), is_main: false, ahead: 6, behind: 0, dirty: 0, radar: None },
            ],
            radar: vec![
                RadarRow { a: "fix-login".into(), b: "dark-mode".into(), file: "src/auth/session.rs".into(), conflict: true },
                RadarRow { a: "orders-docs".into(), b: "payments".into(), file: "README.md".into(), conflict: false },
            ],
            diagrams: vec![("Checkout".into(), "C4"), ("Order states".into(), "UML"), ("Data model".into(), "ER"), ("Sketch".into(), "Canvas")],
            screens: vec![("login".into(), "Sign in".into()), ("orders".into(), "Orders list".into()), ("settings".into(), "Settings".into())],
            notices: vec![(Level::Warn, "Dark mode for settings needs you".into()), (Level::Err, "fix-login and dark-mode change the same lines in session.rs".into()), (Level::Ok, "Refactor payment client finished".into())],
            doc,
            secs,
            hints: vec![],
            keymap: Default::default(),
            canvas: Default::default(),
            cmdline: None,
            complete_sel: 0,
            normal_tabs: true,
            chat: None,
            views: Default::default(),
            drafts: Default::default(),
            peek: None,
            complete_for: String::new(),
            prompt: None,
            secret: false,
            code_branch: None,
            modal: None,
            hits: Hits::default(),
            menu: None,
            toast: None,
            sel_diagram: 0,
            sel_screen: 0,
            sel_worktree: None,
            live: false,
            term_frame: None,
            code_frame: None,
            term_area: Default::default(),
            code_area: Default::default(),
            focus: Focus::Cosmo,
            inside: false,
            enter_soon: false,
            panel: Panel::Sessions,
            panels: Default::default(),
            cursor: Default::default(),
            program_cursor: Default::default(),
            pane_note: None,
            still: false,
            project: demo_project(),
            settings: None,
            ask: Default::default(),
            ask_agent: "Claude Code".into(),
        };
        m.chat = Some(super::chat::demo());
        m.set_tab(tab);
        m
    }

    /// An empty model for the app: the engine fills it every frame.
    pub fn empty(tab: Tab) -> Model {
        let mut m = Model::demo(tab, 0.);
        m.live = true;
        m.workspace.clear();
        m.branch.clear();
        m.sessions.clear();
        m.term.clear();
        m.code.clear();
        m.code_file.clear();
        m.worktrees.clear();
        m.radar.clear();
        m.diagrams.clear();
        m.screens.clear();
        m.notices.clear();
        m.doc = None;
        m.chat = None;
        m.project = super::sheet::Sheet::default();
        m
    }

    /// The session's chat is what its pane shows.
    pub fn chat_on(&self) -> bool {
        // The preview has one sample chat, for its first session.
        self.chat.as_ref().is_some_and(|c| self.live || self.selected_session().is_some_and(|s| s.id == c.run && self.views.get(&s.id) != Some(&false)))
    }

    /// The time animations are drawn at: still when they are off.
    pub fn anim(&self) -> f64 {
        if self.still { 0.0 } else { self.secs }
    }

    /// Show another tab (its key hints come with it): outside its pane,
    /// at the list on Sessions, at the pane on Code.
    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.inside = false;
        self.enter_soon = false;
        self.panel = if tab == Tab::Code { Panel::Main } else { Panel::Sessions };
        self.refresh_hints();
    }

    /// Into the tab's pane, when it has one that takes keys.
    pub fn enter(&mut self) -> bool {
        if self.focus == Focus::Cosmo {
            return false;
        }
        self.inside = true;
        self.panel = Panel::Main;
        self.refresh_hints();
        true
    }

    /// Out of the pane: back to the list on Sessions, to the pane on Code.
    pub fn leave(&mut self) {
        self.inside = false;
        self.enter_soon = false;
        self.panel = if self.tab == Tab::Sessions { Panel::Sessions } else { Panel::Main };
        self.refresh_hints();
    }

    /// The next panel the layout shows (h / l), in the order sessions,
    /// worktrees, the pane.
    pub fn step_panel(&mut self, by: isize) {
        let shown: Vec<Panel> = Panel::ALL.into_iter().filter(|p| self.panels.get() & p.bit() != 0).collect();
        if shown.is_empty() {
            return;
        }
        let at = shown.iter().position(|p| *p == self.panel).map_or(0, |i| i as isize + by);
        self.panel = shown[at.rem_euclid(shown.len() as isize) as usize];
        self.refresh_hints();
    }

    /// The key hints for where the keyboard is: the tab's while outside,
    /// the chat's, the agent terminal's or Neovim's inside.
    pub fn refresh_hints(&mut self) {
        let inside = match (self.inside, self.focus) {
            (true, Focus::Chat) => Some("chat"),
            (true, Focus::Agent) => Some("agent"),
            (true, Focus::Editor) => Some("editor"),
            (true, Focus::Ask) => Some("ask"),
            _ => None,
        };
        self.hints = match inside {
            Some(id) => self.keymap.hints_of(id),
            None => self.keymap.hints(self.tab),
        };
        if !self.normal_tabs {
            self.hints.retain(|(_, id)| id != "next_tab");
        }
    }
}

/// A made-up Project tab: the Plan open at its Requirements.
fn demo_project() -> super::sheet::Sheet {
    use super::sheet::{NavRow, Row, Sheet};
    let nav = |id: &str, label: &str, depth: u16, icon: &'static str, count: &str| NavRow { id: id.into(), label: label.into(), depth, icon, count: count.into() };
    Sheet {
        title: "Project".into(),
        nav: vec![
            nav("plan", "Plan", 0, "project", ""),
            nav("manifest", "Manifest", 1, "", "14"),
            nav("intent", "Intent", 1, "", "✓"),
            nav("requirements", "Requirements", 1, "", "6"),
            nav("step.architecture", "Architecture", 1, "", ""),
            nav("tasks", "Tasks", 1, "", "4"),
            nav("contracts", "API Contracts", 0, "code", "1"),
            nav("memory", "Memory", 0, "folder", "3"),
            nav("skills", "Skills", 0, "star", "12"),
        ],
        nav_sel: 3,
        in_rows: true,
        rows: vec![
            Row::heading("Must"),
            Row::item("R-001", "R-001  Sign in with email and a one-time code", "functional", "Given a known email, a code arrives within a minute and signs the user in."),
            Row::item("R-002", "R-002  Sessions refresh before they expire", "functional", ""),
            Row::item("R-003", "R-003  Pages load in under 300 ms at p95", "non-functional", ""),
            Row::heading("Should"),
            Row::item("R-004", "R-004  Dark mode follows the system", "functional", ""),
        ],
        sel: 1,
        busy: None,
        keys: vec![("make", "write them from the intent".into()), ("add", "add".into()), ("edit", "edit".into()), ("pick", "priority".into()), ("delete", "delete".into())],
    }
}

/// A made-up agent session (generic, no product's look), in the 16
/// terminal colours: the theme decides what they look like.
fn demo_term() -> Vec<Line<'static>> {
    let (user, bullet, dim, ok, add, del, warn) = (Color::Indexed(11), Color::Indexed(12), Color::Indexed(8), Color::Indexed(2), Color::Indexed(2), Color::Indexed(1), Color::Indexed(3));
    let st = |fg: Color| Style::default().fg(fg);
    vec![
        Line::from(vec![Span::styled("> ", st(user)), Span::styled("Fix the login redirect loop when the session cookie expires", st(user).add_modifier(Modifier::BOLD))]),
        Line::from(""),
        Line::from(vec![Span::styled("● ", st(bullet)), Span::raw("Reading the auth middleware first.")]),
        Line::from(vec![Span::styled("  └ ", st(dim)), Span::styled("Read src/auth/middleware.rs (142 lines)", st(dim))]),
        Line::from(vec![Span::styled("● ", st(bullet)), Span::raw("The redirect fires before the refresh token is checked, so an")]),
        Line::from(vec![Span::raw("  expired cookie bounces between /login and /app.")]),
        Line::from(vec![Span::styled("  └ ", st(dim)), Span::styled("Edit src/auth/middleware.rs ", st(dim)), Span::styled("+12 ", st(add)), Span::styled("−4", st(del))]),
        Line::from(vec![Span::styled("     41 ", st(dim)), Span::styled("-    if !session.valid() { return redirect(\"/login\") }", st(del))]),
        Line::from(vec![Span::styled("     41 ", st(dim)), Span::styled("+    if !session.valid() {", st(add))]),
        Line::from(vec![Span::styled("     42 ", st(dim)), Span::styled("+        if let Some(t) = session.refresh().await? { return next(t) }", st(add))]),
        Line::from(vec![Span::styled("     43 ", st(dim)), Span::styled("+        return redirect(\"/login\")", st(add))]),
        Line::from(vec![Span::styled("     44 ", st(dim)), Span::styled("+    }", st(add))]),
        Line::from(vec![Span::styled("● ", st(bullet)), Span::raw("Running the auth tests.")]),
        Line::from(vec![Span::styled("  └ ", st(dim)), Span::styled("cargo test auth", st(dim)), Span::styled("  38 passed", st(ok)), Span::styled("  1 ignored", st(warn))]),
        Line::from(vec![Span::styled("● ", st(bullet)), Span::raw("Adding a test for the expired-cookie case")]),
        Line::from(vec![Span::styled("  └ ", st(dim)), Span::styled("Write tests/auth_refresh.rs (36 lines)", st(dim))]),
        Line::from(""),
        Line::from(vec![Span::styled("✓ ", st(ok)), Span::styled("Expired sessions now refresh before redirecting.", st(ok))]),
    ]
}

/// A made-up file, coloured the way a plain Neovim setup would, in the 16
/// terminal colours (the real one draws with the user's colourscheme).
fn demo_code() -> Vec<Line<'static>> {
    const SRC: &str = r#"use crate::session::{Session, Token};
use axum::response::{IntoResponse, Redirect, Response};

/// Lets a request through when its session is valid, refreshing an
/// expired one first instead of bouncing back to /login.
pub async fn require_session(req: Request, next: Next) -> Response {
    let session = Session::from_cookie(req.headers());
    if !session.valid() {
        if let Some(token) = session.refresh().await {
            return next.run(req.with(token)).await;
        }
        return Redirect::to("/login").into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_expired_cookie_is_refreshed() {
        let app = test_app().with_expired_session();
        let res = app.get("/app").await;
        assert_eq!(res.status(), 200);
    }
}"#;
    SRC.lines().map(highlight).collect()
}

/// Rust, roughly: keywords, types, calls, strings, numbers, comments.
fn highlight(line: &str) -> Line<'static> {
    const KEYWORDS: &[&str] = &["use", "pub", "async", "fn", "let", "if", "return", "mod", "await", "crate", "super", "self", "Some", "mut", "impl", "struct"];
    let ansi = |i: u8| Style::default().fg(Color::Indexed(i));
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") {
        return Line::styled(line.to_string(), ansi(8).add_modifier(Modifier::ITALIC));
    }
    if trimmed.starts_with("#[") {
        return Line::styled(line.to_string(), ansi(6));
    }
    let mut spans = vec![];
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            let end = chars[i + 1..].iter().position(|&x| x == '"').map_or(chars.len(), |p| i + p + 2);
            spans.push(Span::styled(chars[i..end].iter().collect::<String>(), ansi(2)));
            i = end;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let end = chars[i..].iter().position(|x| !(x.is_ascii_alphanumeric() || *x == '_')).map_or(chars.len(), |p| i + p);
            let word: String = chars[i..end].iter().collect();
            let style = if KEYWORDS.contains(&word.as_str()) {
                ansi(5)
            } else if word.starts_with(|c: char| c.is_ascii_uppercase()) {
                ansi(3)
            } else if chars.get(end) == Some(&'(') || chars.get(end) == Some(&'!') {
                ansi(4)
            } else {
                Style::default()
            };
            spans.push(Span::styled(word, style));
            i = end;
        } else if c.is_ascii_digit() {
            let end = chars[i..].iter().position(|x| !x.is_ascii_digit()).map_or(chars.len(), |p| i + p);
            spans.push(Span::styled(chars[i..end].iter().collect::<String>(), ansi(6)));
            i = end;
        } else {
            spans.push(Span::raw(c.to_string()));
            i += 1;
        }
    }
    Line::from(spans)
}

#[cfg(test)]
mod tree_tests {
    use super::*;

    fn tree() -> Menu {
        let leaf = |id: &str, d: u8| MenuItem::node(id, d, None, MenuItem::new(id, "", None, Run::Do(id.into())));
        let branch = |id: &str, d: u8, open: bool| MenuItem::node(id, d, Some(open), MenuItem::new(id, "", None, Run::Fold));
        Menu::tree("t", vec![branch("agents", 0, true), branch("a1", 1, false), leaf("a1:start", 2), leaf("a2", 1), branch("crews", 0, true), leaf("c1", 1), leaf("shell", 0)], None, false)
    }

    fn shown(m: &Menu) -> Vec<String> {
        m.items.iter().map(|it| format!("{}{}", it.guide, it.id)).collect()
    }

    #[test]
    fn a_tree_shows_its_open_branches_with_lines() {
        let mut m = tree();
        assert_eq!(shown(&m), ["agents", "  ├─ a1", "  └─ a2", "crews", "  └─ c1", "shell"]);
        assert!(m.set_fold(1, true, false));
        assert_eq!(shown(&m), ["agents", "  ├─ a1", "  │  └─ a1:start", "  └─ a2", "crews", "  └─ c1", "shell"]);
        assert_eq!(m.parent(2), Some(1));
        assert_eq!(m.parent(1), Some(0));
        assert_eq!(m.parent(0), None);
        // A leaf is no branch; closing the top one hides all under it.
        assert!(!m.set_fold(2, true, false));
        m.sel = 2;
        m.set_fold(0, false, false);
        assert_eq!(shown(&m), ["agents", "crews", "  └─ c1", "shell"]);
    }

    #[test]
    fn a_tree_built_again_keeps_what_was_open_and_selected() {
        let mut old = tree();
        old.set_fold(1, true, false);
        old.sel = 2;
        let mut again = tree();
        again.keep_from(&old, false);
        assert_eq!(again.items[again.sel].id, "a1:start");
        again.fold_id("a1", false, false);
        again.select("a1");
        assert_eq!((again.items.len(), again.items[again.sel].id.as_str()), (6, "a1"));
    }
}
