//! What a screen shows, gathered once per frame: the layouts draw from
//! this and never ask the engine themselves. [`Model::demo`] fills it with
//! made-up data for previews.

use crate::core::diagram::Doc;
pub use crate::core::diagram::Pick;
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
    Diagrams,
    Screens,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Err,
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
    pub worktrees: Vec<WorktreeRow>,
    pub radar: Vec<RadarRow>,
    pub diagrams: Vec<(String, &'static str)>,
    pub screens: Vec<(String, String)>,
    pub notices: Vec<(Level, String)>,
    pub doc: Option<Doc>,
    /// Seconds since start (animations).
    pub secs: f64,
    /// Where the keyboard goes ("NORMAL", "AGENT", "DIAGRAM" …).
    pub mode: String,
    pub hints: Vec<(String, String)>,
    /// Where the diagram canvas was last drawn (for the mouse).
    pub canvas: std::cell::Cell<ratatui::layout::Rect>,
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
            mode: String::new(),
            hints: vec![],
            canvas: Default::default(),
        };
        m.set_tab(tab);
        m
    }

    /// Show another tab (its mode and key hints come with it).
    pub fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        let h = |v: &[(&str, &str)]| v.iter().map(|(k, w)| (k.to_string(), w.to_string())).collect();
        (self.mode, self.hints) = match tab {
            Tab::Sessions => ("AGENT".into(), h(&[("ctrl+n", "new"), ("ctrl+j/k", "switch"), ("ctrl+d", "diagrams"), ("ctrl+o", "screens"), ("ctrl+t", "theme"), ("ctrl+q", "quit")])),
            Tab::Diagrams => ("DIAGRAM".into(), h(&[("a", "add"), ("c", "connect"), ("e", "rename"), ("t", "type"), ("x", "delete"), ("L", "arrange"), ("u", "undo"), ("s", "save")])),
            Tab::Screens => ("SCREENS".into(), h(&[("enter", "open in browser"), ("r", "refresh"), ("esc", "back")])),
        };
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
