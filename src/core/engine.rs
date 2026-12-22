//! The TUI's hold on Cosmo: one workspace, its orchestrator (agents in
//! terminals), its worktrees with their status and the conflict radar, its
//! screens and diagrams. Everything here is the app's own state in
//! `.cosmo/`: what the TUI starts, the desktop app sees, and back.

use anyhow::{Result, anyhow, bail};
use cosmo_core::config::{AppConfig, workspace_trust};
use cosmo_core::conflict_radar::{Checkout, RadarCache, Report};
use cosmo_core::crew::Seat;
use cosmo_core::diagrams::{self, Diagram};
use cosmo_core::orchestrator::{Orchestrator, RunInfo, RunSpec};
use cosmo_core::providers::{AgentKind, Effort, detect};
use cosmo_core::screens::{self, Screen};
use cosmo_core::tasks::Placement;
use cosmo_core::vt::{self, Frame};
use cosmo_core::workspace::Workspace;
use cosmo_core::worktrees::{self, WorktreeInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often worktrees (and their ahead / dirty counts) are read again.
const WORKTREE_EVERY: Duration = Duration::from_secs(4);

/// An agent the user can start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentChoice {
    pub kind: AgentKind,
    pub id: &'static str,
    pub label: &'static str,
    /// `None` until the PATH check has run.
    pub installed: Option<bool>,
}

/// A new session.
#[derive(Clone, Debug)]
pub struct NewSession {
    pub agent: AgentKind,
    pub title: String,
    /// The first message (may be empty: the agent just opens).
    pub prompt: String,
    /// In its own git worktree and branch (else in the checkout).
    pub worktree: bool,
    /// In this folder (a worktree there already) instead.
    pub cwd: Option<PathBuf>,
    /// Its model and reasoning effort ("default", Default: the agent's
    /// settings).
    pub model: String,
    pub effort: Effort,
}

/// The colours an agent's terminal is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermColors {
    pub bg: (u8, u8, u8),
    pub fg: (u8, u8, u8),
    pub cursor: (u8, u8, u8),
    pub selection: (u8, u8, u8),
    pub ansi: [(u8, u8, u8); 16],
}

/// Worktrees read in the background, and a radar over them.
struct Watch {
    list: Mutex<Vec<WorktreeInfo>>,
    generation: AtomicU64,
    stop: AtomicBool,
    radar: RadarCache,
    /// Read again now instead of at the next interval.
    poke: AtomicBool,
}

pub struct Engine {
    pub ws: Workspace,
    pub orch: Orchestrator,
    pub config: AppConfig,
    watch: Arc<Watch>,
    /// The terminal colours: the theme's background and text.
    vt_theme: vt::Theme,
    /// Size each session's terminal was last given.
    sizes: HashMap<String, (u16, u16)>,
}

/// A key to a terminal, encoded the way its program asked for (application
/// cursor keys, the kitty protocol …). False when it encodes to nothing.
pub fn send_key(term: &cosmo_core::term::TermSession, key: &super::keys::Key) -> bool {
    let mods = vt::Mods { shift: key.shift, ctrl: key.ctrl, alt: key.alt, super_key: key.super_key };
    let bytes = term.with(|v| v.encode_key(&key.name, key.text.as_deref(), mods)).unwrap_or_default();
    if bytes.is_empty() {
        return false;
    }
    term.input(&bytes);
    true
}

impl Engine {
    /// Open the workspace at `root` (a folder; git or not).
    pub fn open(root: &Path) -> Result<Engine> {
        let root = root.canonicalize().map_err(|e| anyhow!("{}: {e}", root.display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        let ws = Workspace::open(&root)?;
        let config = AppConfig::load();
        detect::refresh(&config);
        let orch = Orchestrator::new(ws.clone(), config.clone());
        let watch = Arc::new(Watch { list: Mutex::new(vec![]), generation: AtomicU64::new(0), stop: AtomicBool::new(false), radar: RadarCache::default(), poke: AtomicBool::new(false) });
        // Git runs only once the folder is trusted (Cosmo's rule); the
        // watcher waits for that.
        let (w, r) = (watch.clone(), root.clone());
        std::thread::Builder::new().name("worktrees".into()).spawn(move || watch_worktrees(&w, &r))?;
        Ok(Engine { ws, orch, config, watch, vt_theme: vt::Theme::dark(), sizes: HashMap::new() })
    }

    pub fn root(&self) -> &Path {
        &self.ws.root
    }

    pub fn name(&self) -> String {
        self.ws.name()
    }

    /// Agents run only in folders the user trusted (the same list as the app's).
    pub fn trusted(&self) -> bool {
        workspace_trust::is_trusted(&self.ws.root)
    }

    pub fn trust(&self) -> Result<()> {
        workspace_trust::set_trusted(&self.ws.root, true)
    }

    /// Terminal colours from the theme: background, text, cursor,
    /// selection, and the 16 colours agents print with.
    pub fn set_colors(&mut self, c: TermColors) {
        let rgb = |c: (u8, u8, u8)| vt::Rgb(c.0, c.1, c.2);
        let mut t = vt::Theme::dark();
        t.bg = rgb(c.bg);
        t.fg = rgb(c.fg);
        t.cursor = rgb(c.cursor);
        t.selection_bg = rgb(c.selection);
        t.palette16 = c.ansi.map(rgb);
        self.vt_theme = t;
    }

    // ---- agents and sessions -------------------------------------------------

    /// The agents Cosmo knows here, installed ones first.
    pub fn agents(&self) -> Vec<AgentChoice> {
        let mut v: Vec<AgentChoice> = detect::listed()
            .filter(|k| k.spec().available_here())
            .map(|kind| AgentChoice { kind, id: kind.id(), label: kind.label(), installed: detect::installed(kind) })
            .collect();
        v.sort_by_key(|a| a.installed != Some(true));
        v
    }

    /// Start a session. The folder must be trusted ([`Engine::trust`]).
    pub fn start(&mut self, s: NewSession) -> Result<String> {
        if !self.trusted() {
            bail!("this folder is not trusted yet: agents run only in trusted folders");
        }
        if s.worktree && !cosmo_core::git::may_read(&self.ws.root) {
            bail!("a worktree needs a git repository");
        }
        let title = if s.title.trim().is_empty() { s.agent.label().to_string() } else { s.title.trim().to_string() };
        let seat = Seat { agent: s.agent, model: s.model, effort: s.effort, ..Seat::default() };
        let plain = s.prompt.trim().is_empty();
        let id = self.orch.start(RunSpec {
            title,
            prompt: s.prompt,
            seat,
            crew_id: None,
            task_id: None,
            placement: if s.worktree && s.cwd.is_none() { Placement::Worktree } else { Placement::Main },
            cwd: s.cwd,
            parent: None,
            is_leader: true,
            plain,
        });
        Ok(id)
    }

    /// Every session, newest first.
    pub fn runs(&self) -> Vec<RunInfo> {
        let mut v = self.orch.runs();
        v.sort_by_key(|r| std::cmp::Reverse(r.started));
        v
    }

    pub fn run(&self, id: &str) -> Option<RunInfo> {
        self.orch.runs().into_iter().find(|r| r.id == id)
    }

    /// Move the sessions on; true when something changed.
    pub fn tick(&mut self) -> bool {
        self.orch.tick()
    }

    /// The session on screen (Cosmo marks it seen, wakes a sleeping one).
    pub fn view(&mut self, id: Option<&str>) {
        self.orch.set_viewing(id, true);
    }

    pub fn stop(&mut self, id: &str) {
        self.orch.stop(id);
    }

    /// Sessions whose agent is running (or about to).
    pub fn running(&self) -> Vec<RunInfo> {
        use cosmo_core::orchestrator::RunState as S;
        self.orch.runs().into_iter().filter(|r| matches!(r.state, S::Queued | S::Working | S::Waiting | S::WaitingOnAgent | S::Idle)).collect()
    }

    /// The layoff: stop every running agent. Their sessions stay and can be
    /// brought back one by one ([`Engine::reopen`]). How many were stopped.
    pub fn stop_all(&mut self) -> usize {
        let ids: Vec<String> = self.running().into_iter().map(|r| r.id).collect();
        for id in &ids {
            self.orch.stop(id);
        }
        ids.len()
    }

    /// Forget a finished session (its worktree stays).
    pub fn remove(&mut self, id: &str) {
        self.orch.remove(id);
        self.sizes.remove(id);
    }

    /// Bring a finished session back (the agent's own resume).
    pub fn reopen(&mut self, id: &str) -> bool {
        self.orch.reopen(id)
    }

    /// A message, typed into the agent (or queued while it starts; a
    /// finished one is resumed with it).
    pub fn send(&mut self, id: &str, text: &str) -> Result<()> {
        self.orch.send_to_session(id, text)
    }

    /// Sessions that need the user or finished, since last asked.
    pub fn notices(&mut self) -> Vec<(String, bool)> {
        self.orch
            .take_notices()
            .into_iter()
            .map(|n| (n.run_id, matches!(n.kind, cosmo_core::attention::NoticeKind::NeedsYou)))
            .collect()
    }

    // ---- a session's terminal ---------------------------------------------------

    /// The session's screen at `cols × rows` (the terminal is resized to it
    /// first); `None` before its agent started.
    pub fn frame(&mut self, id: &str, cols: u16, rows: u16) -> Option<Frame> {
        let term = self.orch.terminal(id)?;
        if self.sizes.get(id) != Some(&(cols, rows)) {
            self.orch.resize(id, cols, rows);
            self.sizes.insert(id.to_string(), (cols, rows));
        }
        Some(term.frame(&self.vt_theme))
    }

    /// Bytes as typed (keys already encoded).
    pub fn input(&mut self, id: &str, bytes: &[u8]) {
        self.orch.input(id, bytes);
    }

    /// A key, encoded the way the agent asked for (application cursor keys,
    /// the kitty protocol …). False when the session has no terminal.
    pub fn key(&mut self, id: &str, key: &super::keys::Key) -> bool {
        self.orch.terminal(id).is_some_and(|term| send_key(&term, key))
    }

    pub fn paste(&mut self, id: &str, text: &str) {
        self.orch.paste(id, text);
    }

    /// Scroll the session's history (`lines` < 0: back).
    pub fn scroll(&mut self, id: &str, lines: isize) {
        if let Some(t) = self.orch.terminal(id) {
            t.with(|v| v.scroll(lines));
        }
    }

    // ---- worktrees and the radar ------------------------------------------------

    /// The repository's worktrees with their status (read in the background;
    /// empty until the first read, or outside git).
    pub fn worktrees(&self) -> Vec<WorktreeInfo> {
        self.watch.list.lock().map(|l| l.clone()).unwrap_or_default()
    }

    /// Moves whenever the worktree list or the radar changed.
    pub fn worktree_generation(&self) -> u64 {
        self.watch.generation.load(Ordering::Relaxed) + self.watch.radar.generation()
    }

    /// Where parallel worktrees change the same code.
    pub fn radar(&self) -> Report {
        self.watch.radar.get()
    }

    // ---- screens (opened in the browser) ------------------------------------------

    pub fn screens(&self) -> Vec<Screen> {
        screens::list(&self.ws.store)
    }

    /// Open a screen in the system's default browser.
    pub fn open_screen(&self, name: &str) -> Result<PathBuf> {
        let path = screens::html_path(&self.ws.store, name);
        if !path.is_file() {
            bail!("no screen named {name}");
        }
        super::browser::open(&path.display().to_string())?;
        Ok(path)
    }

    // ---- diagrams ------------------------------------------------------------------

    /// Every diagram of the workspace: (key, diagram).
    pub fn diagrams(&self) -> Vec<(String, Diagram)> {
        diagrams::list(&self.ws.store)
    }

    pub fn diagram(&self, key: &str) -> Result<Diagram> {
        diagrams::read(&diagrams::path_of(&self.ws.store, key)?)
    }

    /// Save a diagram; returns its key (it can move, see `diagrams::save`).
    pub fn save_diagram(&self, key: &str, d: &Diagram) -> Result<String> {
        diagrams::save(&self.ws.store, key, d)
    }

    /// A key for a new diagram named `name`.
    pub fn new_diagram_key(&self, name: &str) -> String {
        diagrams::new_key(&self.ws.store, name)
    }

    pub fn delete_diagram(&self, key: &str) -> Result<()> {
        diagrams::delete(&self.ws.store, key)
    }

    /// Sessions that were running when Cosmo last quit start again (when
    /// the folder is trusted and Cosmo's settings say so).
    pub fn resume(&mut self) -> usize {
        if !self.trusted() {
            return 0;
        }
        self.orch.resume_interrupted()
    }

    /// Leave and stop everything: every agent, and the background core.
    pub fn shutdown_all(&mut self) {
        self.shutdown();
        cosmo_core::term::quit_completely();
    }

    /// The colours programs in terminals are drawn with.
    pub fn vt_theme(&self) -> &vt::Theme {
        &self.vt_theme
    }

    /// The worktrees are read again now (one was made or deleted).
    pub fn rescan(&self) {
        self.watch.poke.store(true, Ordering::Relaxed);
    }

    /// Leave with the background core on: agents it runs keep running (the
    /// next start attaches to them), the rest end; sessions are saved.
    pub fn detach(&mut self) {
        self.watch.stop.store(true, Ordering::Relaxed);
        self.orch.detach();
    }

    /// End the agents' processes and save the sessions; the next start
    /// (TUI or app) finds them and can bring them back.
    pub fn shutdown(&mut self) {
        self.watch.stop.store(true, Ordering::Relaxed);
        self.orch.shutdown();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.watch.stop.store(true, Ordering::Relaxed);
    }
}

fn watch_worktrees(w: &Watch, root: &Path) {
    while !w.stop.load(Ordering::Relaxed) {
        if !cosmo_core::git::may_read(root) {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        }
        let list: Vec<WorktreeInfo> = worktrees::with_status(root).into_iter().filter(|w| !w.prunable).collect();
        let base = list.iter().find(|x| x.is_main).and_then(|x| x.branch.clone());
        let changed = w.list.lock().map(|mut l| {
            let differs = !same_list(&l, &list);
            *l = list.clone();
            differs
        });
        if changed.unwrap_or(false) {
            w.generation.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(base) = base {
            let checkouts: Vec<Checkout> = list
                .iter()
                .filter(|x| !x.is_main && x.status.as_ref().is_some_and(|s| s.dirty > 0 || s.ahead > 0))
                .map(|x| Checkout { id: cosmo_core::worktree_meta::key(&x.path), path: x.path.clone() })
                .collect();
            w.radar.refresh(checkouts, base);
        }
        let mut slept = Duration::ZERO;
        while slept < WORKTREE_EVERY && !w.stop.load(Ordering::Relaxed) && !w.poke.swap(false, Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            slept += Duration::from_millis(200);
        }
    }
}

fn same_list(a: &[WorktreeInfo], b: &[WorktreeInfo]) -> bool {
    let key = |w: &WorktreeInfo| (w.path.clone(), w.branch.clone(), w.head.clone(), w.status.as_ref().map(|s| (s.ahead, s.behind, s.dirty)));
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| key(x) == key(y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    #[cfg(unix)]
    use std::time::Instant;

    /// A folder of its own under the temp dir, gone when dropped.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let p = std::env::temp_dir().join(format!("cnt-{name}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status().unwrap().success();
        assert!(ok, "git {args:?}");
    }

    /// A real session end to end: a fake agent in a trusted repo prints,
    /// its screen reaches the TUI, a typed line reaches the agent.
    #[test]
    #[cfg(unix)]
    fn a_session_runs_and_its_screen_and_keys_go_through() {
        let cfg = Tmp::new("cfg");
        // SAFETY: the only test that sets it; Cosmo reads it for its config folder.
        unsafe { std::env::set_var("COSMO_CONFIG_DIR", &cfg.0) };
        let repo = Tmp::new("repo");
        git(&repo.0, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.0.join("a.txt"), "a\n").unwrap();
        git(&repo.0, &["add", "."]);
        git(&repo.0, &["commit", "-qm", "start"]);
        let agent = repo.0.join("agent.sh");
        let typed = repo.0.join("typed.txt");
        std::fs::write(&agent, format!("#!/bin/sh\necho hello from the agent\nread line\necho \"$line\" > '{}'\nsleep 30\n", typed.display())).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut e = Engine::open(&repo.0).unwrap();
        let mut config = e.config.clone();
        config.provider_mut(AgentKind::CLAUDE_CODE).command = agent.display().to_string();
        e.orch.set_config(config);

        let refused = e.start(NewSession { agent: AgentKind::CLAUDE_CODE, title: "t".into(), prompt: String::new(), worktree: false, cwd: None, model: "default".into(), effort: Effort::Default });
        assert!(refused.is_err(), "an untrusted folder runs no agent");
        e.trust().unwrap();
        let id = e.start(NewSession { agent: AgentKind::CLAUDE_CODE, title: "Fake".into(), prompt: String::new(), worktree: false, cwd: None, model: "default".into(), effort: Effort::Default }).unwrap();
        assert_eq!(e.runs()[0].title, "Fake");

        let deadline = Instant::now() + Duration::from_secs(30);
        let mut seen = false;
        while Instant::now() < deadline {
            e.tick();
            if let Some(f) = e.frame(&id, 80, 24)
                && f.text_rows().iter().any(|r| r.contains("hello from the agent"))
            {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(seen, "the agent's screen reached the TUI");

        for c in "ok".chars() {
            assert!(e.key(&id, &crate::core::keys::Key { name: c.to_string(), text: Some(c.to_string()), shift: false, ctrl: false, alt: false, super_key: false }));
        }
        e.key(&id, &crate::core::keys::Key { name: "enter".into(), text: None, shift: false, ctrl: false, alt: false, super_key: false });
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && std::fs::read_to_string(&typed).map(|s| s.trim().to_string()).unwrap_or_default() != "ok" {
            e.tick();
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(std::fs::read_to_string(&typed).unwrap().trim(), "ok", "keys reached the agent");

        // Worktrees are read in the background.
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && e.worktrees().is_empty() {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(e.worktrees().iter().any(|w| w.is_main), "the main checkout is listed");

        assert_eq!(e.running().len(), 1);
        assert_eq!(e.stop_all(), 1, "the layoff stops the one running agent");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && !e.running().is_empty() {
            e.tick();
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(e.running().is_empty(), "nobody is left running");
        assert_eq!(e.runs().len(), 1, "the session stays");
        e.shutdown();
        unsafe { std::env::remove_var("COSMO_CONFIG_DIR") };
    }
}
