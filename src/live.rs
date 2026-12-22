//! The app on a real workspace: what the engine knows, put in the model
//! every frame; the agents' terminals and Neovim sized to their panes.

use crate::core::diagram::Doc;
use crate::core::editor::{self, Editor, Start};
use crate::core::engine::{Engine, NewSession, TermColors};
use crate::theme::Theme;
use crate::ui::model::{Focus, Level, Model, RadarRow, SessionRow, State, Tab, WorktreeRow};
use anyhow::{Result, anyhow};
use cosmo_core::diagrams::Kind;
use cosmo_core::providers::models::{self, ListedModels, ModelEntry};
use cosmo_core::providers::{AgentKind, Effort};
use cosmo_core::shells::Shells;
use cosmo_core::term::TermSession;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the diagram and screen lists are read again.
const LISTS_EVERY: Duration = Duration::from_secs(2);
/// A changed diagram is saved once it has been still this long.
const SAVE_AFTER: Duration = Duration::from_millis(700);
/// Lines of a finished session's log shown in its pane.
const LOG_LINES: usize = 12;

pub struct Live {
    pub e: Engine,
    /// The sessions' ids and folders, in the model's order.
    pub ids: Vec<String>,
    pub cwds: Vec<PathBuf>,
    /// The worktrees' folders, in the model's order.
    pub wt_paths: Vec<PathBuf>,
    /// The diagrams' keys, in the model's order.
    pub diagram_keys: Vec<String>,
    /// Neovim, one per checkout.
    editors: HashMap<PathBuf, Editor>,
    /// The model and effort each agent's new sessions get, as picked in
    /// the new-session tree (until the TUI ends; else the agent's own).
    pub picks: HashMap<AgentKind, (String, Effort)>,
    /// The `nvim` to start, or why there is none.
    nvim: Result<PathBuf, String>,
    /// Neovim of this checkout could not start: why.
    nvim_failed: HashMap<PathBuf, String>,
    /// Neovim quit on its own (`:qa`) since last asked.
    pub editor_closed: bool,
    /// A diagram was loaded: the canvas fits it on its next frame.
    pub doc_loaded: bool,
    /// The selected diagram changed: when it was seen changing.
    doc_edit: Option<Instant>,
    lists_at: Option<Instant>,
    worktree_gen: Option<u64>,
    /// The session Cosmo was told is on screen.
    viewing: Option<Option<String>>,
    term_size: (u16, u16),
    code_size: (u16, u16),
    /// New sessions get their own worktree.
    pub worktrees: bool,
    /// The agent `:hire` starts when none is named.
    pub agent: Option<String>,
    /// New worktrees being made (`worktree_create` jobs).
    pub wt_jobs: Vec<u64>,
    /// Cosmo's settings file, when last read (edited in Neovim: read again).
    config_stamp: Option<std::time::SystemTime>,
    /// Where the `cosmo` command's calls arrive.
    pub control: Option<cosmo_core::control::Server>,
    /// Plain terminals of the workspace (listed after the agents; they
    /// keep running in the background core like the agents do).
    pub shells: Shells,
    /// An agent's sign-in, in a terminal of its own (`:accounts`).
    pub logins: Vec<Login>,
    /// The size each terminal was last given.
    sizes: HashMap<String, (u16, u16)>,
    /// Select this row once it is listed (a terminal just opened).
    pub select_next: Option<String>,
    /// The workspace's scheduled automations.
    pub sched: crate::automate::Scheduler,
    /// Agents asked for their models (on a thread each), as the desktop
    /// app does: the levels each model takes come from these listings.
    model_jobs: Vec<(AgentKind, std::sync::mpsc::Receiver<Result<Vec<ModelEntry>>>)>,
}

/// An agent's sign-in running in a terminal.
pub struct Login {
    pub id: String,
    pub title: String,
    pub agent: String,
    /// The saved account it signs in to (else the agent's own folder).
    pub account: Option<String>,
    pub provider: Option<cosmo_core::accounts::Provider>,
    pub session: Arc<TermSession>,
    /// A plugin's pane, not a sign-in: it just goes when it ends.
    pub pane: bool,
}

/// When Cosmo's settings file last changed.
fn config_stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(cosmo_core::config::AppConfig::dir().join("config.json")).and_then(|m| m.modified()).ok()
}

/// The theme's colours for programs in terminals.
pub fn term_colors(t: &Theme) -> TermColors {
    let c = |name: &str| {
        let r = t.c(name);
        (r.0, r.1, r.2)
    };
    TermColors { bg: c("bg"), fg: c("fg"), cursor: c("accent"), selection: c("selection"), ansi: t.ansi.map(|r| (r.0, r.1, r.2)) }
}

impl Live {
    pub fn open(root: &Path, t: &Theme, cfg: &crate::config::Config) -> Result<Live> {
        let mut e = Engine::open(root)?;
        // Agents run in Cosmo's background core (this program with
        // --pty-daemon) when Cosmo's settings keep them running.
        cosmo_core::term::set_background(e.config.keep_running_in_background, std::env::current_exe().ok());
        cosmo_core::term::warm_background();
        e.set_colors(term_colors(t));
        e.resume();
        let nvim = editor::find(&cfg.editor).map(|(p, _)| p).ok_or_else(|| format!("\"{}\" is not Neovim, or is not on PATH", cfg.editor));
        let shells = Shells::restore(&e.ws.store);
        cosmo_core::plugins::fire(&e.ws.store, e.root(), cosmo_core::plugins::Event::WorkspaceFocused, &[]);
        // First in the recent folders (`:workspaces`, the desktop app's list).
        let mut app_cfg = cosmo_core::config::AppConfig::load();
        if app_cfg.touch_recent(e.root()) {
            _ = app_cfg.save_recent();
        }
        Ok(Live {
            e,
            ids: vec![],
            cwds: vec![],
            wt_paths: vec![],
            diagram_keys: vec![],
            editors: HashMap::new(),
            picks: HashMap::new(),
            nvim,
            nvim_failed: HashMap::new(),
            editor_closed: false,
            doc_loaded: false,
            doc_edit: None,
            lists_at: None,
            worktree_gen: None,
            viewing: None,
            term_size: (80, 24),
            code_size: (80, 24),
            worktrees: cfg.worktrees,
            agent: cfg.agent.clone(),
            wt_jobs: vec![],
            config_stamp: config_stamp(),
            control: crate::app::control_server(),
            shells,
            logins: vec![],
            sizes: HashMap::new(),
            select_next: None,
            sched: crate::automate::Scheduler::default(),
            model_jobs: vec![],
        })
    }

    /// Ask installed agents for their models, off the UI thread, when a
    /// listing is a day old or (Codex, OpenCode) lacks each model's levels,
    /// as the desktop app does; `models::begin` keeps it to one try an hour.
    fn refresh_models(&mut self) {
        for kind in AgentKind::all() {
            if self.model_jobs.iter().any(|(k, _)| *k == kind) || cosmo_core::providers::detect::installed(kind) != Some(true) {
                continue;
            }
            let settings = self.e.config.provider(kind);
            if !models::begin(&settings, false) {
                continue;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || _ = tx.send(models::list(&settings)));
            self.model_jobs.push((kind, rx));
        }
    }

    /// Listings that came in: into Cosmo's settings (read fresh first, so
    /// the desktop app's changes stay) and the running sessions'.
    fn models_listed(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let mut got = vec![];
        self.model_jobs.retain(|(kind, rx)| {
            let res = match rx.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(res) => res,
                Err(TryRecvError::Disconnected) => Err(anyhow!("stopped")),
            };
            models::finish(*kind);
            // A failed listing keeps the last one; it is tried again in an hour.
            if let Ok(list) = res {
                got.push((*kind, ListedModels { with_levels: true, at: models::now_secs(), models: list }));
            }
            false
        });
        if got.is_empty() {
            return;
        }
        let mut c = cosmo_core::config::AppConfig::load();
        for (kind, listed) in got {
            c.provider_mut(kind).listed = Some(listed.clone());
            self.e.config.provider_mut(kind).listed = Some(listed);
        }
        if c.save().is_ok() {
            self.config_saved();
        }
        self.e.orch.set_config(self.e.config.clone());
    }

    /// The worktree list is read again on the next frame.
    pub fn refresh_worktrees(&mut self) {
        self.worktree_gen = None;
        self.e.rescan();
    }

    /// New worktrees made, or failed.
    fn worktree_jobs(&mut self, m: &mut Model, t: &Theme) {
        if self.wt_jobs.is_empty() {
            return;
        }
        use cosmo_core::worktree_create::{self as wtc, JobState};
        let mine: Vec<_> = wtc::jobs().into_iter().filter(|j| self.wt_jobs.contains(&j.id)).collect();
        for job in mine {
            match &job.state {
                JobState::Running => continue,
                JobState::Done => {
                    m.say(Level::Ok, t.text_with("notice.worktree_ready", &|k| (k == "branch").then(|| job.branch.clone())));
                    self.refresh_worktrees();
                }
                JobState::Failed(e) => m.say(Level::Err, format!("{}: {e}", t.text("notice.worktree_failed"))),
                JobState::Cancelled => {}
            }
            wtc::mark_handled(job.id);
            wtc::dismiss(job.id);
            self.wt_jobs.retain(|id| *id != job.id);
        }
    }

    /// Cosmo's settings changed on disk (`:settings`): read again.
    fn reload_config(&mut self, m: &mut Model) {
        if config_stamp() != self.config_stamp {
            self.reload_config_now(m);
        }
    }

    /// Saved here: not a change to read again.
    pub fn config_saved(&mut self) {
        self.config_stamp = config_stamp();
    }

    pub fn reload_config_now(&mut self, m: &mut Model) {
        self.config_stamp = config_stamp();
        let cfg = cosmo_core::config::AppConfig::load();
        cosmo_core::term::set_background(cfg.keep_running_in_background, None);
        self.e.orch.set_config(cfg.clone());
        self.e.config = cfg;
        m.say(Level::Ok, "Cosmo's settings read again");
    }

    pub fn set_theme(&mut self, t: &Theme) {
        self.e.set_colors(term_colors(t));
    }

    /// The selected session's id.
    pub fn selected(&self, m: &Model) -> Option<String> {
        self.ids.get(m.selected).cloned()
    }

    /// Everything the engine knows, into the model.
    pub fn sync(&mut self, m: &mut Model, t: &Theme) {
        self.e.tick();
        self.shells.tick();
        self.logins_done(m, t);
        for said in self.sched.tick(&mut self.e, t) {
            m.notices.insert(0, (Level::Info, said.clone()));
            m.say(Level::Info, said);
        }
        m.workspace = self.e.name();
        m.ask_agent = self.e.config.default_agent.label().to_string();
        let now = cosmo_core::automations::schedule::local_time(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0));
        m.clock = now.rsplit(' ').next().unwrap_or_default().to_string();
        self.sessions(m, t);
        self.worktree_rows(m);
        if self.lists_at.is_none_or(|at| at.elapsed() >= LISTS_EVERY) {
            self.lists_at = Some(Instant::now());
            self.lists(m);
            self.refresh_models();
        }
        if !self.model_jobs.is_empty() {
            self.models_listed();
        }
        self.diagram(m);
        self.worktree_jobs(m, t);
        if self.lists_at.is_some_and(|at| at.elapsed() < Duration::from_millis(50)) {
            self.reload_config(m);
        }
        self.panes(m, t);
    }

    fn sessions(&mut self, m: &mut Model, t: &Theme) {
        let selected = self.ids.get(m.selected).cloned();
        let runs = self.e.runs();
        self.ids = runs.iter().map(|r| r.id.clone()).collect();
        self.cwds = runs.iter().map(|r| r.cwd.clone()).collect();
        m.sessions = runs
            .iter()
            .map(|r| SessionRow { id: r.id.clone(), title: r.title.clone(), agent: r.agent.label().to_string(), state: State::from_run(r.state), branch: r.branch.clone(), context: None, turns: 0, last: r.last_line.clone(), unseen: r.unseen })
            .collect();
        // Then the plain terminals and the sign-ins.
        let kind = t.text("shell.kind");
        for s in self.shells.list() {
            let title = s.entry.name.clone().unwrap_or_else(|| t.text_with("shell.title", &|k| (k == "n").then(|| s.entry.n.to_string())));
            let (state, last) = match (&s.session, &s.error) {
                (_, Some(why)) => (State::Failed, why.clone()),
                (None, None) => (State::Queued, crate::theme::user::pretty(&s.entry.cwd)),
                (Some(_), None) => (State::Idle, crate::theme::user::pretty(&s.entry.cwd)),
            };
            self.ids.push(s.entry.id.clone());
            self.cwds.push(s.entry.cwd.clone());
            m.sessions.push(SessionRow { id: s.entry.id.clone(), title, agent: kind.clone(), state, branch: None, context: None, turns: 0, last, unseen: false });
        }
        for l in &self.logins {
            self.ids.push(l.id.clone());
            self.cwds.push(PathBuf::new());
            let (state, last) = if l.pane { (State::Idle, t.text("plugins.pane")) } else { (State::Waiting, t.text("account.signing_in")) };
            m.sessions.push(SessionRow { id: l.id.clone(), title: l.title.clone(), agent: l.agent.clone(), state, branch: None, context: None, turns: 0, last, unseen: false });
        }
        let selected = self.select_next.take().filter(|id| self.ids.contains(id)).or(selected);
        m.selected = selected.and_then(|id| self.ids.iter().position(|x| *x == id)).unwrap_or(0).min(self.ids.len().saturating_sub(1));
        // Cosmo marks a session seen (and wakes a sleeping one) when shown.
        let on_screen = (m.tab == Tab::Sessions).then(|| self.ids.get(m.selected).cloned()).flatten().filter(|id| self.term_of(id).is_none() && !self.is_shell(id));
        if self.viewing.as_ref() != Some(&on_screen) {
            self.e.view(on_screen.as_deref());
            self.viewing = Some(on_screen);
        }
        for (id, needs) in self.e.notices() {
            let title = runs.iter().find(|r| r.id == id).map(|r| r.title.clone()).unwrap_or_default();
            let (level, key) = if needs { (Level::Warn, "notice.needs") } else { (Level::Ok, "notice.done") };
            let text = t.text_with(key, &|k| (k == "title").then(|| title.clone()));
            m.notices.insert(0, (level, text.clone()));
            m.notices.truncate(30);
            m.say(level, text);
        }
    }

    fn worktree_rows(&mut self, m: &mut Model) {
        let generation = self.e.worktree_generation();
        if self.worktree_gen == Some(generation) {
            return;
        }
        self.worktree_gen = Some(generation);
        let list = self.e.worktrees();
        let report = self.e.radar();
        let name = |p: &Path| list.iter().find(|w| w.path == p).and_then(|w| w.branch.clone()).unwrap_or_else(|| p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default());
        m.radar = report
            .meetings
            .iter()
            .flat_map(|mt| {
                let (a, b) = (name(&report.checkouts[mt.a].path), name(&report.checkouts[mt.b].path));
                mt.clashes.iter().map(move |c| RadarRow { a: a.clone(), b: b.clone(), file: c.path.clone(), conflict: c.kind.is_conflict() })
            })
            .collect();
        m.worktrees = list
            .iter()
            .map(|w| {
                let branch = w.branch.clone().unwrap_or_else(|| w.head.chars().take(8).collect());
                let (ahead, behind, dirty) = w.status.as_ref().map(|s| (s.ahead, s.behind, s.dirty)).unwrap_or((0, 0, 0));
                let mine: Vec<&RadarRow> = m.radar.iter().filter(|r| r.a == branch || r.b == branch).collect();
                let radar = (!mine.is_empty()).then(|| (mine.iter().any(|r| r.conflict), mine.len()));
                WorktreeRow { branch, is_main: w.is_main, ahead, behind, dirty, radar }
            })
            .collect();
        self.wt_paths = list.iter().map(|w| w.path.clone()).collect();
        m.branch = list.iter().find(|w| w.is_main).and_then(|w| w.branch.clone()).unwrap_or_default();
        if m.sel_worktree.is_some_and(|i| i >= m.worktrees.len()) {
            m.sel_worktree = None;
        }
    }

    fn lists(&mut self, m: &mut Model) {
        let diagrams = self.e.diagrams();
        let current = self.diagram_keys.get(m.sel_diagram).cloned();
        self.diagram_keys = diagrams.iter().map(|(k, _)| k.clone()).collect();
        m.diagrams = diagrams.iter().map(|(_, d)| (d.title.clone(), Kind::from_id(&d.kind).map(|k| k.tag()).unwrap_or("?"))).collect();
        // The open diagram changed in its file (an agent edited it): read
        // again, as one undo step, unless it has changes of its own to save.
        if let Some(doc) = m.doc.as_mut()
            && !doc.dirty
            && !doc.dragging()
            && let Some((_, d)) = doc.key.as_ref().and_then(|k| diagrams.iter().find(|(key, _)| key == k))
            && *d != doc.d
        {
            doc.replace(d.clone(), true);
        }
        // The open diagram may have moved (a new one sorts in).
        let open = m.doc.as_ref().and_then(|d| d.key.clone()).or(current);
        m.sel_diagram = open.and_then(|k| self.diagram_keys.iter().position(|x| *x == k)).unwrap_or(m.sel_diagram).min(self.diagram_keys.len().saturating_sub(1));
        m.screens = self.e.screens().into_iter().map(|s| (s.name, s.title)).collect();
        if m.sel_screen >= m.screens.len() {
            m.sel_screen = 0;
        }
    }

    /// The selected diagram, loaded; a changed one saved once it is still.
    fn diagram(&mut self, m: &mut Model) {
        let want = self.diagram_keys.get(m.sel_diagram).cloned();
        let have = m.doc.as_ref().and_then(|d| d.key.clone());
        if want.is_some() && want != have {
            self.save_doc(m);
            if let Some(key) = want
                && let Ok(d) = self.e.diagram(&key)
            {
                m.doc = Some(Doc::new(Some(key), d));
                self.doc_loaded = true;
                self.doc_edit = None;
            }
        }
        let Some(doc) = m.doc.as_ref() else { return };
        if !doc.dirty || doc.dragging() {
            self.doc_edit = None;
            return;
        }
        match self.doc_edit {
            None => self.doc_edit = Some(Instant::now()),
            Some(at) if at.elapsed() >= SAVE_AFTER => self.save_doc(m),
            Some(_) => {}
        }
    }

    /// Writes the open diagram if it changed.
    pub fn save_doc(&mut self, m: &mut Model) {
        let Some(doc) = m.doc.as_mut() else { return };
        if !doc.dirty {
            return;
        }
        let key = doc.key.clone().unwrap_or_else(|| self.e.new_diagram_key(&doc.d.title));
        match self.e.save_diagram(&key, &doc.d) {
            Ok(saved) => {
                doc.key = Some(saved);
                doc.dirty = false;
                self.doc_edit = None;
                self.lists_at = None;
            }
            Err(e) => m.say(Level::Err, format!("could not save the diagram: {e:#}")),
        }
    }

    /// A new diagram of `kind` named `title`: saved, then shown.
    pub fn new_diagram(&mut self, m: &mut Model, kind: Kind, title: &str) {
        self.save_doc(m);
        let mut doc = Doc::blank(kind, title);
        doc.key = Some(self.e.new_diagram_key(title));
        m.doc = Some(doc);
        self.save_doc(m);
        self.lists(m);
        self.doc_loaded = true;
    }

    /// The worktree picked in the list, unless it is the main checkout.
    pub fn picked_worktree(&self, m: &Model) -> Option<PathBuf> {
        let i = m.sel_worktree?;
        m.worktrees.get(i).filter(|w| !w.is_main)?;
        self.wt_paths.get(i).cloned()
    }

    /// The checkout the Code tab works in: the worktree picked in the
    /// list, else the selected session's folder, else the workspace.
    pub fn code_root(&self, m: &Model) -> PathBuf {
        if let Some(p) = m.sel_worktree.and_then(|i| self.wt_paths.get(i)) {
            return p.clone();
        }
        if let Some(c) = self.cwds.get(m.selected).filter(|c| c.is_dir()) {
            return c.clone();
        }
        self.e.root().to_path_buf()
    }

    /// Neovim in `root`, started when it is not running.
    fn editor(&mut self, root: &Path) -> Option<&mut Editor> {
        if let Some(ed) = self.editors.get(root)
            && !ed.alive()
        {
            self.editors.remove(root);
            self.editor_closed = true;
            return None;
        }
        if !self.editors.contains_key(root) {
            let program = self.nvim.clone().ok()?;
            if self.nvim_failed.contains_key(root) {
                return None;
            }
            let (cols, rows) = self.code_size;
            match Editor::start(Start { program, root: root.to_path_buf(), file: None, clean: false }, cols, rows) {
                Ok(ed) => {
                    self.editors.insert(root.to_path_buf(), ed);
                }
                Err(e) => {
                    self.nvim_failed.insert(root.to_path_buf(), format!("{e:#}"));
                    return None;
                }
            }
        }
        self.editors.get_mut(root)
    }

    /// Opens `file` (relative to the Code tab's checkout) at `line`.
    pub fn open_file(&mut self, m: &Model, file: &str, line: Option<u32>) -> Result<()> {
        let root = self.code_root(m);
        let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { root.join(file) };
        let ed = self.editor(&root).ok_or_else(|| anyhow!("Neovim is not running"))?;
        // A fresh one needs a moment before its socket answers.
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match ed.open(&path, line) {
                Ok(()) => return Ok(()),
                Err(e) if Instant::now() >= deadline => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(60)),
            }
        }
    }

    /// Changes not written in any Neovim.
    pub fn unsaved(&self) -> usize {
        self.editors.values().filter(|e| e.alive()).map(|e| e.unsaved().unwrap_or(0)).sum()
    }

    /// The program in the focused pane gets a key.
    /// The Code tab's Neovim's mode, asked now (see `Editor::mode`).
    pub fn editor_mode(&self, m: &Model) -> Option<(String, bool)> {
        self.editors.get(&self.code_root(m))?.mode()
    }

    pub fn key_to_pane(&mut self, m: &Model, key: &crate::core::keys::Key) {
        match m.focus {
            Focus::Agent => {
                if let Some(id) = self.selected(m) {
                    match self.term_of(&id) {
                        Some(term) => _ = crate::core::engine::send_key(&term, key),
                        None => _ = self.e.key(&id, key),
                    }
                }
            }
            Focus::Editor => {
                let root = self.code_root(m);
                if let Some(ed) = self.editors.get(&root) {
                    ed.key(key);
                }
            }
            Focus::Cosmo | Focus::Chat | Focus::Ask => {}
        }
    }

    pub fn paste_to_pane(&mut self, m: &Model, text: &str) {
        match m.focus {
            Focus::Agent => {
                if let Some(id) = self.selected(m) {
                    match self.term_of(&id) {
                        Some(term) => term.paste(text),
                        None => self.e.paste(&id, text),
                    }
                }
            }
            Focus::Editor => {
                let root = self.code_root(m);
                if let Some(ed) = self.editors.get(&root) {
                    ed.paste(text);
                }
            }
            Focus::Cosmo | Focus::Chat | Focus::Ask => {}
        }
    }

    /// The mouse over a pane, at a cell of it.
    pub fn mouse_to_pane(&mut self, m: &Model, action: cosmo_core::vt::MouseAction, button: Option<cosmo_core::vt::MouseButton>, col: u16, row: u16, held: bool) {
        use cosmo_core::vt::MouseButton as B;
        match m.tab {
            Tab::Sessions => {
                let Some(id) = self.selected(m) else { return };
                let Some(term) = self.term_of(&id).or_else(|| self.e.orch.terminal(&id)) else { return };
                if term.with(|v| v.mouse_tracking()).unwrap_or(false) {
                    let bytes = term.with(|v| v.encode_mouse(action, button, cosmo_core::vt::Mods::default(), col as f32 + 0.5, row as f32 + 0.5, 1., 1., held)).unwrap_or_default();
                    if !bytes.is_empty() {
                        term.input(&bytes);
                    }
                } else if let Some(b @ (B::WheelUp | B::WheelDown)) = button {
                    term.with(|v| v.scroll(if b == B::WheelUp { -3 } else { 3 }));
                }
            }
            Tab::Code => {
                let root = self.code_root(m);
                if let Some(ed) = self.editors.get(&root) {
                    ed.mouse(action, button, col, row, held);
                }
            }
            _ => {}
        }
    }

    /// The selected agent's screen and Neovim's, sized to their panes, and
    /// who gets the keys.
    fn panes(&mut self, m: &mut Model, t: &Theme) {
        let area = m.term_area.get();
        if area.width > 1 && area.height > 1 {
            self.term_size = (area.width, area.height);
        }
        let sel = self.selected(m);
        let run = sel.as_ref().and_then(|id| self.e.run(id));
        let other = sel.as_ref().and_then(|id| self.term_of(id));
        let has_term = sel.as_ref().is_some_and(|id| self.e.orch.has_terminal(id));
        m.term_frame = match (&sel, &other, has_term) {
            (Some(id), Some(term), _) => {
                let size = self.term_size;
                if self.sizes.get(id) != Some(&size) {
                    term.resize(size.0, size.1);
                    self.sizes.insert(id.clone(), size);
                }
                Some(term.frame(self.e.vt_theme()))
            }
            (Some(id), None, true) => self.e.frame(id, self.term_size.0, self.term_size.1),
            _ => None,
        };
        let live_agent = (other.is_some() || run.as_ref().is_some_and(|r| r.state.is_live())) && m.term_frame.is_some();

        let area = m.code_area.get();
        if area.width > 1 && area.height > 1 {
            self.code_size = (area.width, area.height);
        }
        m.code_frame = None;
        let mut editor_up = false;
        if m.tab == Tab::Code {
            let root = self.code_root(m);
            m.code_file = crate::theme::user::pretty(&root);
            m.code_branch = self.wt_paths.iter().position(|p| *p == root).and_then(|i| m.worktrees.get(i)).map(|w| w.branch.clone());
            let (cols, rows) = self.code_size;
            let vt = self.e.vt_theme().clone();
            if let Some(ed) = self.editor(&root) {
                m.code_frame = Some(ed.frame(&vt, cols, rows));
                editor_up = true;
            }
        }
        let chat = self.chat(m, sel.as_deref(), run.as_ref(), other.is_some());
        let was = m.focus;
        m.focus = match m.tab {
            Tab::Sessions if chat => Focus::Chat,
            Tab::Sessions if live_agent => Focus::Agent,
            Tab::Code if editor_up => Focus::Editor,
            // The bar under the diagram: what is asked of an agent.
            Tab::Diagrams if m.doc.is_some() => Focus::Ask,
            _ => Focus::Cosmo,
        };
        if m.focus == Focus::Cosmo {
            // No pane that takes keys (any more): outside it.
            m.inside = false;
        } else if m.enter_soon {
            m.enter_soon = false;
            m.inside = true;
            m.refresh_hints();
        }
        if m.focus != was {
            m.refresh_hints();
        }
        m.pane_note = self.note(m, t, run.as_ref());
    }

    /// The selected session as a chat, when it is shown as one: its record
    /// read again when it changed. False: its terminal (or nothing) shows.
    ///
    /// A chat is the default for agents Cosmo reads a record of; their own
    /// terminal comes forward by itself while they ask something on it.
    fn chat(&mut self, m: &mut Model, sel: Option<&str>, run: Option<&cosmo_core::orchestrator::RunInfo>, shell: bool) -> bool {
        let (Some(id), Some(r)) = (sel, run) else {
            Self::leave_chat(m);
            return false;
        };
        let has_term = self.e.orch.has_terminal(id);
        if let Some(p) = m.peek.as_mut()
            && p.run == id
        {
            // The agent's own screen came forward for a command: the chat
            // again once the agent wrote to it (a turn ran), or its screen
            // is back at its prompt after leaving it (a panel was closed),
            // or never left it (the command did its work at once).
            let wrote = self.e.orch.chat(id).is_some_and(|v| v.entries.iter().skip(p.seen).any(|e| !matches!(e.item, cosmo_core::session::ChatItem::UserMessage { .. })));
            let at_prompt = self.e.orch.terminal(id).is_none_or(|t| matches!(t.reading(), (cosmo_core::term::Activity::Idle, true)));
            if !at_prompt {
                p.left_prompt = true;
            }
            let settled = at_prompt && (p.left_prompt || p.at.elapsed() > std::time::Duration::from_millis(1500));
            if wrote || settled || !has_term {
                m.peek = None;
                m.views.remove(id);
            }
        }
        let wanted = m.views.get(id).copied().unwrap_or(r.chat_source.is_structured());
        if shell || !wanted || (r.screen_prompt && has_term) {
            Self::leave_chat(m);
            return false;
        }
        if m.chat.as_ref().is_none_or(|c| c.run != id) {
            Self::leave_chat(m);
            let mut c = crate::ui::chat::Chat::new(id);
            if let Some(d) = m.drafts.remove(id) {
                c.set_draft(d);
            }
            m.chat = Some(c);
        }
        let rev = self.e.orch.chat_revision(id);
        if let Some(c) = m.chat.as_mut() {
            c.agent = r.agent.label().to_string();
            if c.kind != Some(r.agent) || c.cwd != r.cwd {
                c.kind = Some(r.agent);
                c.cwd = r.cwd.clone();
                c.slash_all = None;
            }
            c.model = r.model.clone();
            let p = self.e.config.provider(r.agent);
            c.model_label = if r.model.is_empty() || r.model == "default" { String::new() } else { p.model_label(&r.model) };
            c.effort = r.effort;
            c.efforts = p.effort_choices(if r.model.is_empty() { "default" } else { &r.model });
            c.state = r.state;
            c.started = r.started;
            c.last_line = r.last_line.clone();
            c.starting = r.starting;
            if c.view.as_ref().is_none_or(|v| v.revision != rev) {
                c.set_view(self.e.orch.chat(id));
            }
        }
        true
    }

    /// The chat goes; what was being written stays for its session.
    fn leave_chat(m: &mut Model) {
        if let Some(c) = m.chat.take()
            && !c.draft.is_empty()
        {
            m.drafts.insert(c.run, c.draft);
        }
    }

    /// What an empty pane says.
    fn note(&self, m: &Model, t: &Theme, run: Option<&cosmo_core::orchestrator::RunInfo>) -> Option<(String, Vec<String>)> {
        let key = |action: &str| m.keymap.labels(action).into_iter().next().unwrap_or_default();
        let fill = |k: &str, vars: &[(&str, String)]| t.text_with(k, &|name| vars.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone()));
        match m.tab {
            Tab::Sessions => {
                if !self.e.trusted() {
                    return Some((t.text("pane.untrusted"), vec![t.text("pane.untrusted_hint")]));
                }
                if let Some(s) = self.ids.get(m.selected).and_then(|id| self.shells.get(id)) {
                    return match &s.error {
                        Some(why) => Some((t.text("pane.shell_failed"), vec![why.clone()])),
                        None if m.term_frame.is_none() => Some((t.text("pane.shell_starting"), vec![])),
                        None => None,
                    };
                }
                let Some(r) = run else {
                    return Some((t.text("pane.no_sessions"), vec![fill("pane.no_sessions_hint", &[("key", key("new"))])]));
                };
                if m.term_frame.is_some() {
                    return None;
                }
                if r.state.is_live() {
                    return Some((fill("pane.starting", &[("agent", r.agent.label().to_string())]), vec![]));
                }
                let mut lines = vec![t.text("pane.stopped_hint"), String::new()];
                let log = self.e.orch.log(&r.id);
                lines.extend(log.iter().rev().take(LOG_LINES).rev().cloned());
                Some((fill("pane.stopped", &[("title", r.title.clone())]), lines))
            }
            Tab::Code => {
                if m.code_frame.is_some() {
                    return None;
                }
                match &self.nvim {
                    Err(why) => Some((t.text("pane.no_nvim"), vec![why.clone(), t.text("pane.no_nvim_hint")])),
                    Ok(_) => match self.nvim_failed.get(&self.code_root(m)) {
                        Some(why) => Some((t.text("pane.nvim_failed"), vec![why.clone()])),
                        None => Some((t.text("pane.nvim_starting"), vec![])),
                    },
                }
            }
            _ => None,
        }
    }

    /// Starts a session; the agent by id or name, else the configured one,
    /// else the first installed. The folder must be trusted. In `cwd`
    /// (a worktree picked in the list), else in a new worktree when the
    /// settings say so.
    pub fn hire(&mut self, agent: Option<&str>, prompt: &str, cwd: Option<PathBuf>) -> Result<String> {
        let choices = self.e.agents();
        let pick = |w: &str| choices.iter().find(|a| a.id.eq_ignore_ascii_case(w) || a.label.eq_ignore_ascii_case(w)).map(|a| a.kind);
        let kind: AgentKind = match agent.or(self.agent.as_deref()) {
            Some(w) => pick(w).ok_or_else(|| anyhow!("no agent named {w}: {}", choices.iter().map(|a| a.id).collect::<Vec<_>>().join(", ")))?,
            None => choices.iter().find(|a| a.installed == Some(true)).or(choices.first()).map(|a| a.kind).ok_or_else(|| anyhow!("no agent is installed"))?,
        };
        let title: String = prompt.lines().next().unwrap_or_default().chars().take(48).collect();
        let worktree = self.worktrees && cosmo_core::git::may_read(self.e.root()) && !self.wt_paths.is_empty();
        // The model and effort picked for it in the new-session tree.
        let (model, effort) = self.picks.get(&kind).cloned().unwrap_or_else(|| ("default".into(), Effort::Default));
        let id = self.e.start(NewSession { agent: kind, title, prompt: prompt.to_string(), worktree, cwd, model, effort })?;
        self.ids.insert(0, id.clone());
        Ok(id)
    }

    /// Leaving: Neovims end, agents keep running in Cosmo's background
    /// core when it is on (the next start finds them), sessions are saved.
    /// `everything`: the agents and the background core end too.
    pub fn close(&mut self, m: &mut Model, everything: bool) {
        self.save_doc(m);
        for ed in self.editors.values() {
            ed.kill();
        }
        self.editors.clear();
        for l in &self.logins {
            l.session.kill();
        }
        cosmo_core::plugins::fire(&self.e.ws.store, self.e.root(), cosmo_core::plugins::Event::WorkspaceClosed, &[]);
        if everything {
            self.shells.shutdown();
            self.e.shutdown_all();
        } else {
            self.shells.detach();
            self.e.detach();
        }
    }

    // ---- terminals and sign-ins ------------------------------------------------

    /// The terminal of a row that is not an agent (a shell, a sign-in).
    pub fn term_of(&self, id: &str) -> Option<Arc<TermSession>> {
        match self.shells.get(id) {
            Some(s) => s.session.clone(),
            None => self.logins.iter().find(|l| l.id == id).map(|l| l.session.clone()),
        }
    }

    pub fn is_shell(&self, id: &str) -> bool {
        self.shells.get(id).is_some()
    }

    pub fn is_login(&self, id: &str) -> bool {
        self.logins.iter().any(|l| l.id == id)
    }

    /// A new terminal in `cwd`, selected once it is listed.
    pub fn open_shell(&mut self, cwd: &Path) -> Result<String> {
        let id = self.shells.open(cwd)?;
        self.select_next = Some(id.clone());
        Ok(id)
    }

    /// Ends a terminal or a sign-in.
    pub fn close_term(&mut self, id: &str) {
        if self.is_shell(id) {
            self.shells.close(id);
        } else if let Some(i) = self.logins.iter().position(|l| l.id == id) {
            let l = self.logins.remove(i);
            l.session.kill();
        }
        self.sizes.remove(id);
    }

    /// Sign-ins whose program ended: gone from the list, with a word on
    /// whether the account is signed in now.
    fn logins_done(&mut self, m: &mut Model, t: &Theme) {
        let (gone, kept): (Vec<Login>, Vec<Login>) = std::mem::take(&mut self.logins).into_iter().partition(|l| l.session.try_wait().is_some());
        self.logins = kept;
        for l in gone {
            l.session.forget();
            if l.pane {
                continue;
            }
            let account = l.account.as_deref().and_then(|id| cosmo_core::accounts::get().get(id).cloned());
            let ok = match &account {
                Some(a) => cosmo_core::accounts::signed_in(a, &cosmo_core::accounts::home(a)),
                None => true,
            };
            let (level, key) = if ok { (Level::Ok, "account.signed_in") } else { (Level::Warn, "account.not_signed_in") };
            m.say(level, t.text_with(key, &|k| (k == "title").then(|| l.title.clone())));
        }
    }
}
