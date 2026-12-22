//! What the desktop app does beyond the sessions, as commands: lists to
//! pick from (long ones searched by typing), questions before anything is
//! lost, Neovim for text (logs, diffs, notes, settings), and the slow work
//! (git, GitHub, disk scans) off the UI thread.

use super::{App, Confirm};
use crate::core::commands::Command as C;
use crate::ui::model::{Level, Menu, MenuItem, Modal, Run, Tab};
use cosmo_core::gh;
use cosmo_core::git::FileChange;
use cosmo_core::orchestrator::{Applied, RunSpec};
use cosmo_core::providers::{AgentKind, Permission};
use cosmo_core::session::history::{self, HistoryAgent, SessionSummary};
use cosmo_core::tasks::Placement;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::path::{Path, PathBuf};

/// Work finished off the UI thread, applied on the next frame.
pub type Done = Box<dyn FnOnce(&mut App) + Send>;

/// The lists last shown, so a pick can name an item by its place.
#[derive(Default)]
pub struct Lists {
    history: Vec<SessionSummary>,
    prs: Vec<gh::PullRequest>,
    issues: Vec<gh::Issue>,
    runs: Vec<gh::Run>,
    ports: Vec<cosmo_core::ports::WorkspacePort>,
    /// The checkout the changes are of, and its changed files.
    changes: (PathBuf, Vec<FileChange>),
}

/// What the command line is asking for, instead of a command.
#[derive(Clone, Debug)]
pub enum Pending {
    /// A reply to an inbox question.
    Reply(String),
    /// A token, a folder on a machine (extras.rs).
    Extra(super::extras::Ask),
    /// A row of the Project tab or of Settings (sheets.rs).
    Sheet(super::sheets::Ask),
}

/// When a time was, in local time ("2026-12-20 21:08").
fn when(unix: i64) -> String {
    cosmo_core::automations::schedule::local_time(unix)
}

fn gh_when(s: &str) -> String {
    gh::parse_time(s).map(when).unwrap_or_default()
}

/// A one-line version of `text`, at most `max` characters.
fn short(text: &str, max: usize) -> String {
    history::one_line(text, max)
}

impl App {
    /// Runs `work` off the UI thread; `done` gets its result on a frame.
    pub(super) fn background<R: Send + 'static>(&self, work: impl FnOnce() -> R + Send + 'static, done: impl FnOnce(&mut App, R) + Send + 'static) {
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let r = work();
            let f: Done = Box::new(move |app: &mut App| {
                // "Reading…" is over.
                app.m.toast = None;
                done(app, r)
            });
            _ = tx.send(f);
        });
    }

    /// The finished background work, applied.
    pub(super) fn finish_jobs(&mut self) {
        while let Ok(f) = self.jobs.1.try_recv() {
            f(self);
        }
    }

    /// A message box with a close key.
    pub(super) fn info(&mut self, title: String, lines: Vec<Line<'static>>) {
        let (_, no) = self.m.keymap.answers();
        self.m.modal = Some(Modal { title, lines, answers: vec![(no, self.t.text("menu.close"), false)] });
        self.confirm = Some(Confirm::Info);
    }

    fn dim(&self) -> Style {
        Style::default().fg(self.t.c("dim").color())
    }

    /// The checkout the git commands work in (the Code tab's).
    fn checkout(&self) -> Option<PathBuf> {
        self.live.as_ref().map(|l| l.code_root(&self.m))
    }

    /// Shows `text` in Neovim (a log, a diff), from a file of its own.
    fn show_text(&mut self, name: &str, text: &str) {
        let dir = std::env::temp_dir().join("cosmo-nerd-tui");
        let file = dir.join(name.replace(['/', '\\', ' '], "-"));
        let written = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, text));
        match written {
            Ok(()) => self.open_in_editor(&file, None),
            Err(e) => self.m.say(Level::Err, format!("{}: {e}", file.display())),
        }
    }

    /// Opens `file` in Neovim on the Code tab.
    pub(super) fn open_in_editor(&mut self, file: &Path, line: Option<u32>) {
        let Some(l) = self.live.as_mut() else { return };
        self.m.set_tab(Tab::Code);
        if let Err(e) = l.open_file(&self.m, &file.to_string_lossy(), line) {
            self.m.say(Level::Err, format!("{}: {e:#}", file.display()));
        }
    }

    fn browse(&mut self, url: &str) {
        match crate::core::browser::open(url) {
            Ok(()) => self.m.say(Level::Ok, self.t.text("notice.opened")),
            Err(e) => self.m.say(Level::Err, format!("{url}: {e:#}")),
        }
    }

    /// A session just started: shown on the Sessions tab.
    pub(super) fn show_session(&mut self, id: String) {
        if let Some(l) = self.live.as_mut() {
            l.ids.insert(0, id);
        }
        self.m.selected = 0;
        self.m.sel_worktree = None;
        self.m.set_tab(Tab::Sessions);
        self.m.enter_soon = true;
    }

    /// A new session with `prompt` (an issue, a failing run) by the
    /// default agent, in a worktree when the settings say so.
    pub(super) fn hand_over(&mut self, title: &str, prompt: &str) {
        let Some(l) = self.live.as_mut() else { return };
        if !l.e.trusted() {
            return self.m.say(Level::Warn, self.t.text("pane.untrusted_hint"));
        }
        match l.hire(None, prompt, None) {
            Ok(id) => {
                _ = l.e.orch.rename(&id, title);
                self.show_session(id);
            }
            Err(e) => self.m.say(Level::Err, format!("{e:#}")),
        }
    }

    /// The feature commands; the rest go back to [`App::command`].
    pub(super) fn feature(&mut self, cmd: C) -> Option<C> {
        let Some(l) = self.live.as_mut() else {
            return match cmd {
                C::Memo(_) | C::AllHands(_) | C::Handoff(_) | C::Restart | C::Model(_) | C::Access(_) | C::Inbox | C::History(_) | C::Tasks | C::Crew { .. } | C::Worktree(_) | C::DropWorktree | C::Changes | C::Commit(_) | C::Push | C::Pull | C::Prs | C::Issues | C::Ci | C::Usage | C::Ports | C::Notes | C::Doctor => {
                    self.m.say(Level::Info, self.t.text("notice.preview_only"));
                    None
                }
                other => Some(other),
            };
        };
        let sel = l.selected(&self.m);
        let need_session = |app: &mut App| app.m.say(Level::Info, app.t.text("notice.no_session"));
        match cmd {
            C::Memo(text) => match sel {
                Some(id) => match l.e.orch.send_to_session(&id, &text) {
                    Ok(()) => self.m.say(Level::Ok, self.t.text("notice.sent")),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                },
                None => need_session(self),
            },
            C::AllHands(text) => match l.e.orch.broadcast(&text, None) {
                Ok(n) => self.m.say(Level::Ok, self.t.text_n("notice.sent_to", n, &|k| (k == "n").then(|| n.to_string()))),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            C::Handoff(agent) => {
                let Some(id) = sel else { {
                    need_session(self);
                    return None;
                } };
                let kind = l.e.agents().into_iter().find(|a| a.id.eq_ignore_ascii_case(&agent) || a.label.eq_ignore_ascii_case(&agent)).map(|a| a.kind);
                match kind {
                    Some(k) => match l.e.orch.handoff(&id, k) {
                        Ok(new) => self.show_session(new),
                        Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                    },
                    None => self.m.say(Level::Warn, format!("no agent named {agent}")),
                }
            }
            C::Restart => match sel {
                Some(id) => {
                    if let Err(e) = l.e.orch.restart(&id) {
                        self.m.say(Level::Err, format!("{e:#}"));
                    }
                }
                None => need_session(self),
            },
            C::Model(model) => match sel {
                Some(id) => match l.e.orch.set_model(&id, &model) {
                    Ok(a) => self.applied(a, &model),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                },
                None => need_session(self),
            },
            C::Access(a) => match sel {
                Some(id) => {
                    let p = match a.as_str() {
                        "plan" => Permission::Plan,
                        "auto" => Permission::Auto,
                        "full" => Permission::Full,
                        _ => Permission::Cli,
                    };
                    match l.e.orch.set_access(&id, p) {
                        Ok(applied) => self.applied(applied, &a),
                        Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                    }
                }
                None => need_session(self),
            },
            C::Inbox => self.inbox(),
            C::History(words) => {
                self.m.say(Level::Info, self.t.text("notice.reading"));
                self.background(
                    || history::scan(&history::Roots::user(), 120, 400),
                    move |app, found| {
                        let mut items = vec![];
                        for (i, s) in found.iter().enumerate() {
                            let agent = match s.agent {
                                Some(HistoryAgent::Codex) => "Codex",
                                _ => "Claude Code",
                            };
                            let title = if s.title.is_empty() { short(&s.first_prompt, 60) } else { short(&s.title, 60) };
                            let folder = Path::new(&s.cwd).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                            items.push(MenuItem::new(title, format!("{agent} · {folder} · {}", when(s.updated)), None, Run::Do(format!("resume {i}"))));
                        }
                        app.lists.history = found;
                        let mut mn = Menu::searchable(app.t.text("menu.history"), items, &app.t);
                        if let Some(q) = mn.query.as_mut() {
                            q.push_str(&words);
                        }
                        mn.refilter(&app.t);
                        app.m.menu = Some(mn);
                    },
                );
            }
            C::Tasks => {
                let tasks = cosmo_core::tasks::load(&l.e.ws.store);
                if tasks.is_empty() {
                    {
                    self.m.say(Level::Info, self.t.text("notice.no_tasks"));
                    return None;
                }
                }
                let items = tasks.iter().map(|t| MenuItem::new(t.title.clone(), format!("{:?}", t.status).to_lowercase(), None, Run::Do(format!("task {}", t.id)))).collect();
                self.m.menu = Some(Menu::searchable(self.t.text("menu.tasks"), items, &self.t));
            }
            C::Crew { name, prompt } => {
                let crews = cosmo_core::crew::load(&l.e.ws.store);
                let Some(name) = name else {
                    if crews.is_empty() {
                        // None yet: where they are made.
                        self.open_settings(Some("crews"));
                        return None;
                    }
                    let mut items: Vec<MenuItem> = crews.iter().map(|c| MenuItem::new(c.name.clone(), format!("{} + {}", c.leader.agent.label(), c.members.len()), None, Run::Type(format!("crew {} ", c.id)))).collect();
                    items.push(MenuItem::new(self.t.text("crews.new"), self.t.text("menu.crews_edit"), Some('n'), Run::Do("palette-settings crews".into())));
                    self.m.menu = Some(Menu::new(self.t.text("menu.crews"), items, None));
                    return None;
                };
                let Some(crew) = crews.into_iter().find(|c| c.id == name || c.name.eq_ignore_ascii_case(&name)) else {
                    {
                    self.m.say(Level::Warn, format!("no crew named {name}"));
                    return None;
                }
                };
                if !l.e.trusted() {
                    {
                    self.m.say(Level::Warn, self.t.text("pane.untrusted_hint"));
                    return None;
                }
                }
                let mut seat = crew.leader.clone();
                if seat.permission == Permission::Inherit {
                    seat.permission = Permission::Cli;
                }
                let worktree = l.worktrees && cosmo_core::git::may_read(l.e.root());
                let title = if prompt.is_empty() { crew.name.clone() } else { short(&prompt, 48) };
                let id = l.e.orch.start(RunSpec {
                    title,
                    plain: prompt.is_empty(),
                    prompt,
                    seat,
                    crew_id: Some(crew.id.clone()),
                    task_id: None,
                    placement: if worktree { Placement::Worktree } else { Placement::Main },
                    cwd: None,
                    parent: None,
                    is_leader: true,
                });
                self.show_session(id);
            }
            C::Worktree(name) => {
                if !cosmo_core::git::may_read(l.e.root()) {
                    {
                    self.m.say(Level::Warn, self.t.text("notice.not_git"));
                    return None;
                }
                }
                let root = l.e.root().to_path_buf();
                let pr = name.trim().starts_with('#').then(|| cosmo_core::worktree_create::parse_pr_ref(name.trim())).flatten();
                let req = cosmo_core::worktree_create::CreateRequest {
                    from: cosmo_core::source_control::default_base_ref(&root).unwrap_or_else(|| "HEAD".into()),
                    base: l.e.config.worktree_base(),
                    name: if pr.is_some() { String::new() } else { name },
                    pr,
                    parent: None,
                    origin: cosmo_core::worktree_meta::Origin::App,
                    cfg: cosmo_core::git::worktree_config(&l.e.ws.store),
                    root,
                };
                l.wt_jobs.push(cosmo_core::worktree_create::start(req));
                self.m.say(Level::Info, self.t.text("notice.worktree_making"));
            }
            C::DropWorktree => {
                let Some(i) = self.m.sel_worktree else {
                    {
                    self.m.say(Level::Info, self.t.text("notice.pick_worktree"));
                    return None;
                }
                };
                let (Some(path), Some(row)) = (l.wt_paths.get(i).cloned(), self.m.worktrees.get(i).cloned()) else { return None };
                if row.is_main {
                    {
                    self.m.say(Level::Warn, self.t.text("notice.main_stays"));
                    return None;
                }
                }
                let busy = l.e.runs().into_iter().any(|r| r.state.is_live() && cosmo_core::git::inside(&r.cwd, &path));
                if busy {
                    {
                    self.m.say(Level::Warn, self.t.text("notice.worktree_busy"));
                    return None;
                }
                }
                let removal = cosmo_core::worktrees::inspect_removal(&path);
                let dim = self.dim();
                let t = &self.t;
                let mut lines = vec![Line::from(t.text_with("drop.question", &|k| (k == "branch").then(|| row.branch.clone()))), Line::from("")];
                if !removal.dirty.is_empty() {
                    let n = removal.dirty.len();
                    lines.push(Line::styled(t.text_n("drop.dirty", n, &|k| (k == "n").then(|| n.to_string())), Style::default().fg(t.c("err").color())));
                    for f in removal.dirty.iter().take(6) {
                        lines.push(Line::styled(format!("  {f}"), dim));
                    }
                }
                lines.push(Line::styled(t.text("drop.note"), dim));
                let yes_no = (t.text("drop.yes"), t.text("trust.no"));
                self.ask(t.text("drop.title"), lines, yes_no, Confirm::DropWorktree { path, force: !removal.dirty.is_empty() });
            }
            C::Changes => {
                let cwd = self.checkout()?;
                self.background(
                    {
                        let cwd = cwd.clone();
                        move || cosmo_core::git::status(&cwd)
                    },
                    move |app, found| match found {
                        Ok(files) => app.changes_menu(cwd, files),
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            C::Commit(msg) => self.git_job("notice.committed", move |cwd| cosmo_core::source_control::commit_all(cwd, &msg)),
            C::Push => self.git_job("notice.pushed", |cwd| match cosmo_core::source_control::upstream(cwd) {
                Some(_) => cosmo_core::source_control::push(cwd),
                None => {
                    let branch = cosmo_core::git::current_branch(cwd).ok_or_else(|| anyhow::anyhow!("not on a branch"))?;
                    cosmo_core::source_control::publish(cwd, "origin", &branch)
                }
            }),
            C::Pull => self.git_job("notice.pulled", cosmo_core::source_control::pull),
            C::Prs => {
                let root = l.e.root().to_path_buf();
                self.gh_list(move || Ok(gh::pull_requests(&root)?), |app, prs: Vec<gh::PullRequest>| {
                    let items = prs
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let draft = if p.is_draft { " · draft" } else { "" };
                            MenuItem::new(format!("#{} {}", p.number, short(&p.title, 60)), format!("{} → {} · {}{draft} · {}", p.head_ref_name, p.base_ref_name, p.author.login, gh_when(&p.updated_at)), None, Run::Do(format!("pr {i}")))
                        })
                        .collect();
                    app.lists.prs = prs;
                    app.m.menu = Some(Menu::searchable(app.t.text("menu.prs"), items, &app.t));
                });
            }
            C::Issues => {
                let root = l.e.root().to_path_buf();
                self.gh_list(move || Ok(gh::issues(&root)?), |app, issues: Vec<gh::Issue>| {
                    let items = issues
                        .iter()
                        .enumerate()
                        .map(|(i, is)| {
                            let labels = is.labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ");
                            MenuItem::new(format!("#{} {}", is.number, short(&is.title, 60)), format!("{} · {labels}", is.author.login), None, Run::Do(format!("issue {i}")))
                        })
                        .collect();
                    app.lists.issues = issues;
                    app.m.menu = Some(Menu::searchable(app.t.text("menu.issues"), items, &app.t));
                });
            }
            C::Ci => {
                let root = l.e.root().to_path_buf();
                self.gh_list(move || Ok(gh::runs(&root)?), |app, runs: Vec<gh::Run>| {
                    let items = runs
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            let state = if r.status == "completed" { r.conclusion.as_str() } else { r.status.as_str() };
                            MenuItem { danger: r.conclusion == "failure", ..MenuItem::new(format!("{} · {}", r.workflow_name, short(&r.display_title, 50)), format!("{} · {state} · {}", r.head_branch, gh_when(&r.created_at)), None, Run::Do(format!("run {i}"))) }
                        })
                        .collect();
                    app.lists.runs = runs;
                    app.m.menu = Some(Menu::searchable(app.t.text("menu.ci"), items, &app.t));
                });
            }
            C::Usage => {
                self.background(
                    || cosmo_core::session::limits::collect(&cosmo_core::session::limits::Roots::user()),
                    |app, all| {
                        let dim = app.dim();
                        let mut lines = vec![];
                        for r in &all {
                            lines.push(Line::styled(r.provider.clone(), Style::default().add_modifier(Modifier::BOLD)));
                            for w in &r.windows {
                                let bar = meter(w.used_percent, 20);
                                let resets = w.resets_at.map(|t| format!("  resets {}", cosmo_core::session::limits::clock(t))).unwrap_or_default();
                                lines.push(Line::from(vec![Span::raw(format!("  {:<10} {bar} {:>3.0}%", w.label, w.used_percent)), Span::styled(resets, dim)]));
                            }
                            if let Some(lim) = &r.limit {
                                lines.push(Line::styled(format!("  {lim:?}"), dim));
                            }
                        }
                        if lines.is_empty() {
                            lines.push(Line::styled(app.t.text("usage.none"), dim));
                        }
                        app.info(app.t.text("usage.title"), lines);
                    },
                );
            }
            C::Ports => {
                let folders: Vec<PathBuf> = l.wt_paths.clone();
                self.background(
                    move || cosmo_core::ports::attribute(cosmo_core::ports::listeners(), &folders),
                    |app, found| {
                        if found.is_empty() {
                            return app.m.say(Level::Info, app.t.text("notice.no_ports"));
                        }
                        let items = found
                            .iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let owner = p.owner.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                                MenuItem::new(format!(":{}  {}", p.listener.port, p.listener.process), format!("{owner} · pid {}", p.listener.pid.unwrap_or(0)), None, Run::Do(format!("port {i}")))
                            })
                            .collect();
                        app.lists.ports = found;
                        app.m.menu = Some(Menu::new(app.t.text("menu.ports"), items, None));
                    },
                );
            }
            C::Notes => {
                let dir = l.e.ws.store.memory_dir();
                let notes = cosmo_core::memory::list(&l.e.ws.store);
                let mut items: Vec<MenuItem> = notes.iter().map(|n| MenuItem::new(n.name.clone(), short(&cosmo_core::memory::summary(&n.body), 60), None, Run::Do(format!("open {}", dir.join(&n.name).display())))).collect();
                items.push(MenuItem::new(self.t.text("menu.new_note"), crate::theme::user::pretty(&dir), Some('n'), Run::Do(format!("open {}", dir.join("new-note.md").display()))));
                self.m.menu = Some(Menu::searchable(self.t.text("menu.notes"), items, &self.t));
            }
            C::Doctor => {
                let (root, config) = (l.e.root().to_path_buf(), l.e.config.clone());
                self.m.say(Level::Info, self.t.text("notice.reading"));
                self.background(
                    move || cosmo_core::doctor::run(Some(&root), &config),
                    |app, checks| {
                        let t = &app.t;
                        let dim = app.dim();
                        let mut lines = vec![];
                        for c in &checks {
                            use cosmo_core::doctor::Level as L;
                            let (mark, color) = match c.level {
                                L::Pass => ("✓", "ok"),
                                L::Warn => ("!", "warn"),
                                L::Fail => ("✗", "err"),
                            };
                            lines.push(Line::from(vec![Span::styled(format!("{mark} "), Style::default().fg(t.c(color).color())), Span::raw(format!("{} · {}", c.group, c.message))]));
                            if let Some(fix) = &c.fix
                                && c.level != L::Pass
                            {
                                lines.push(Line::styled(format!("    {fix}"), dim));
                            }
                        }
                        app.info(t.text("doctor.title"), lines);
                    },
                );
            }
            C::Settings => self.open_settings(None),
            other => return Some(other),
        }
        None
    }

    fn applied(&mut self, a: Applied, what: &str) {
        let key = match a {
            Applied::Live => "notice.applied_now",
            Applied::NextResume => "notice.applied_later",
        };
        self.m.say(Level::Ok, self.t.text_with(key, &|k| (k == "what").then(|| what.to_string())));
    }

    /// A GitHub list, read off the UI thread.
    fn gh_list<T: Send + 'static>(&mut self, read: impl FnOnce() -> anyhow::Result<Vec<T>> + Send + 'static, show: impl FnOnce(&mut App, Vec<T>) + Send + 'static) {
        if !gh::available() {
            return self.m.say(Level::Warn, self.t.text("notice.no_gh"));
        }
        self.m.say(Level::Info, self.t.text("notice.reading"));
        self.background(read, move |app, r| match r {
            Ok(v) if v.is_empty() => app.m.say(Level::Info, app.t.text("notice.none")),
            Ok(v) => show(app, v),
            Err(e) => app.m.say(Level::Err, format!("{e:#}")),
        });
    }

    /// A git command in the Code tab's checkout, off the UI thread.
    fn git_job(&mut self, done_key: &'static str, f: impl FnOnce(&Path) -> anyhow::Result<()> + Send + 'static) {
        let Some(cwd) = self.checkout() else { return };
        self.m.say(Level::Info, self.t.text("notice.working"));
        self.background(
            move || f(&cwd),
            move |app, r| match r {
                Ok(()) => {
                    app.m.say(Level::Ok, app.t.text(done_key));
                    if let Some(l) = app.live.as_mut() {
                        l.refresh_worktrees();
                    }
                }
                Err(e) => app.m.say(Level::Err, format!("{e:#}")),
            },
        );
    }

    fn changes_menu(&mut self, cwd: PathBuf, files: Vec<FileChange>) {
        let t = &self.t;
        if files.is_empty() {
            return self.m.say(Level::Info, t.text("notice.clean"));
        }
        let mut items = vec![
            MenuItem::new(t.text("changes.commit"), t.text("changes.commit_about"), Some('c'), Run::Type("commit ".into())),
            MenuItem::new(t.text("changes.stage_all"), String::new(), Some('a'), Run::Do("stage-all".into())),
            MenuItem::new(t.text("changes.push"), String::new(), Some('p'), Run::Command("push".into())),
        ];
        for (i, f) in files.iter().enumerate() {
            let state = if cosmo_core::git_ops::is_conflict(&f.code) {
                cosmo_core::git_ops::conflict_label(&f.code).to_string()
            } else {
                let staged = if f.staged() { t.text("changes.staged") } else { String::new() };
                format!("{} {staged}", f.code.trim())
            };
            items.push(MenuItem::new(f.path.clone(), state, None, Run::Do(format!("file {i}"))));
        }
        let branch = cosmo_core::git::current_branch(&cwd).unwrap_or_default();
        self.lists.changes = (cwd, files);
        self.m.menu = Some(Menu::searchable(format!("{} · {branch}", t.text("menu.changes")), items, t));
    }

    /// The inbox: questions and approvals agents wait on.
    fn inbox(&mut self) {
        let Some(l) = self.live.as_ref() else { return };
        let store = &l.e.ws.store;
        let open: Vec<_> = cosmo_core::inbox::load(store).into_iter().filter(|i| i.state == cosmo_core::inbox::InboxState::Open).collect();
        let gates: Vec<_> = cosmo_core::gates::load(store).into_iter().filter(|g| g.answer.is_none()).collect();
        if open.is_empty() && gates.is_empty() {
            return self.m.say(Level::Info, self.t.text("notice.inbox_empty"));
        }
        let mut items = vec![];
        for i in &open {
            let kind = format!("{:?}", i.kind).to_lowercase();
            items.push(MenuItem { danger: matches!(i.kind, cosmo_core::inbox::InboxKind::Error), ..MenuItem::new(short(&i.title, 60), format!("{} · {kind} · {}", i.from, when(i.created)), None, Run::Do(format!("inbox {}", i.id))) });
        }
        for g in &gates {
            items.push(MenuItem::new(short(&g.question, 60), format!("{} · gate · {}", g.from, when(g.created)), None, Run::Do(format!("gate {}", g.id))));
        }
        self.m.menu = Some(Menu::searchable(self.t.text("menu.inbox"), items, &self.t));
    }

    /// A menu item's own action (`Run::Do`): "resume 3", "file 2" …
    pub(super) fn act(&mut self, what: &str) {
        let (verb, arg) = what.split_once(' ').unwrap_or((what, ""));
        let n: usize = arg.split_whitespace().next().and_then(|a| a.parse().ok()).unwrap_or(usize::MAX);
        let t = self.t.clone();
        match verb {
            // From the command palette.
            "palette-worktree" if n < self.m.worktrees.len() => {
                self.m.set_tab(Tab::Code);
                self.m.sel_worktree = Some(n);
                self.m.panel = crate::ui::model::Panel::Worktrees;
            }
            "palette-diagram" if n < self.m.diagrams.len() => {
                self.m.set_tab(Tab::Diagrams);
                self.m.sel_diagram = n;
            }
            "palette-settings" => self.open_settings(Some(arg)),
            // Where the diagram's bar sends, picked from its list.
            "ask-to" => self.ask_to(arg),
            // A model picked from `/model`: "set-model RUN MODEL".
            "set-model" => {
                if let Some((run, model)) = arg.split_once(' ') {
                    let (run, model) = (run.to_string(), model.trim().to_string());
                    self.set_model(&run, &model);
                }
            }
            // A level picked from `/effort`: "set-effort RUN LEVEL".
            "set-effort" => {
                if let Some((run, level)) = arg.split_once(' ')
                    && let Some(e) = cosmo_core::providers::Effort::ALL.into_iter().find(|e| super::chat::effort_word(*e) == level.trim())
                {
                    let run = run.to_string();
                    self.set_effort(&run, e);
                }
            }
            // From the new-session list: an agent, its chat at once.
            "new-session" => self.command(&format!("hire {arg}")),
            "pick-model" | "pick-effort" => self.launcher_pick(verb, arg),
            "new-crew" => self.launcher_new_crew(arg),
            "open" => self.open_in_editor(Path::new(arg), None),
            "resume" => {
                let Some(s) = self.lists.history.get(n).cloned() else { return };
                let Some(l) = self.live.as_mut() else { return };
                let agent = match s.agent {
                    Some(HistoryAgent::Codex) => AgentKind::CODEX,
                    _ => AgentKind::CLAUDE_CODE,
                };
                let title = if s.title.is_empty() { short(&s.first_prompt, 48) } else { s.title.clone() };
                match l.e.orch.start_resumed(agent, &s.id, s.path.clone(), PathBuf::from(&s.cwd), &title) {
                    Ok(id) => self.show_session(id),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "task" => {
                let Some(l) = self.live.as_mut() else { return };
                match l.e.orch.start_task(arg) {
                    Ok(id) => self.show_session(id),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "inbox" => {
                let Some(l) = self.live.as_ref() else { return };
                let Some(item) = cosmo_core::inbox::load(&l.e.ws.store).into_iter().find(|i| i.id == arg) else { return };
                let mut lines: Vec<Line<'static>> = item.body.lines().take(16).map(|s| Line::from(s.to_string())).collect();
                lines.push(Line::from(""));
                let (yes, no) = self.m.keymap.answers();
                let id = item.id.clone();
                match item.kind {
                    cosmo_core::inbox::InboxKind::Approval => {
                        self.m.modal = Some(Modal { title: short(&item.title, 60), lines, answers: vec![(yes, t.text("inbox.approve"), false), (no, t.text("inbox.deny"), true)] });
                        self.confirm = Some(Confirm::Approve(id));
                    }
                    cosmo_core::inbox::InboxKind::Question => {
                        self.m.menu = None;
                        self.pending = Some(Pending::Reply(id));
                        self.m.prompt = Some(t.text("inbox.reply"));
                        self.m.cmdline = Some(String::new());
                        self.info(short(&item.title, 60), lines);
                        // The question stays readable above the reply line.
                        self.m.modal = None;
                        self.confirm = None;
                        self.m.say(Level::Info, short(&item.body, 120));
                    }
                    _ => {
                        if let Some(l) = self.live.as_ref() {
                            _ = cosmo_core::inbox::update(&l.e.ws.store, &id, |i| i.state = cosmo_core::inbox::InboxState::Archived);
                        }
                        self.info(short(&item.title, 60), lines);
                    }
                }
            }
            "gate" => {
                let Some(l) = self.live.as_ref() else { return };
                let Some(g) = cosmo_core::gates::load(&l.e.ws.store).into_iter().find(|g| g.id == arg) else { return };
                let items = g.options.iter().map(|o| MenuItem::new(o.clone(), String::new(), None, Run::Do(format!("resolve {} {o}", g.id)))).collect();
                self.m.menu = Some(Menu::new(short(&g.question, 60), items, None));
            }
            "resolve" => {
                let Some(l) = self.live.as_ref() else { return };
                let (id, answer) = arg.split_once(' ').unwrap_or((arg, ""));
                match cosmo_core::gates::resolve(&l.e.ws.store, id, answer, "you") {
                    Ok(_) => self.m.say(Level::Ok, t.text("notice.answered")),
                    Err(e) => self.m.say(Level::Err, format!("{e:?}")),
                }
            }
            "pr" => {
                let Some(p) = self.lists.prs.get(n).cloned() else { return };
                let items = vec![
                    MenuItem::new(t.text("gh.open"), p.url.clone(), Some('o'), Run::Do(format!("url {}", p.url))),
                    MenuItem::new(t.text("gh.pr_worktree"), p.head_ref_name.clone(), Some('w'), Run::Command(format!("worktree #{}", p.number))),
                ];
                self.m.menu = Some(Menu::new(format!("#{} {}", p.number, short(&p.title, 50)), items, None));
            }
            "issue" => {
                let Some(is) = self.lists.issues.get(n).cloned() else { return };
                let items = vec![
                    MenuItem::new(t.text("gh.open"), is.url.clone(), Some('o'), Run::Do(format!("url {}", is.url))),
                    MenuItem::new(t.text("gh.hand_over"), t.text("gh.hand_over_about"), Some('h'), Run::Do(format!("issue-agent {n}"))),
                ];
                self.m.menu = Some(Menu::new(format!("#{} {}", is.number, short(&is.title, 50)), items, None));
            }
            "issue-agent" => {
                let (Some(is), Some(l)) = (self.lists.issues.get(n).cloned(), self.live.as_ref()) else { return };
                let root = l.e.root().to_path_buf();
                self.m.say(Level::Info, t.text("notice.reading"));
                self.background(
                    move || gh::issue(&root, is.number).map(|d| (is, d)),
                    |app, r| match r {
                        Ok((is, d)) => {
                            let prompt = gh::issue_prompt(is.number, &is.title, &is.url, &d.body, &d.comments);
                            app.hand_over(&format!("#{} {}", is.number, short(&is.title, 40)), &prompt);
                        }
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            "run" => {
                let Some(r) = self.lists.runs.get(n).cloned() else { return };
                let mut items = vec![MenuItem::new(t.text("gh.open"), r.url.clone(), Some('o'), Run::Do(format!("url {}", r.url)))];
                if r.conclusion == "failure" {
                    items.push(MenuItem::new(t.text("ci.log"), t.text("ci.log_about"), Some('l'), Run::Do(format!("run-log {n}"))));
                    items.push(MenuItem::new(t.text("ci.fix"), t.text("ci.fix_about"), Some('f'), Run::Do(format!("run-fix {n}"))));
                }
                self.m.menu = Some(Menu::new(format!("{} · {}", r.workflow_name, short(&r.display_title, 40)), items, None));
            }
            "run-log" | "run-fix" => {
                let (Some(r), Some(l)) = (self.lists.runs.get(n).cloned(), self.live.as_ref()) else { return };
                let root = l.e.root().to_path_buf();
                let fix = verb == "run-fix";
                self.m.say(Level::Info, t.text("notice.reading"));
                self.background(
                    move || gh::failed_log(&root, r.database_id).map(|log| (r, log)),
                    move |app, res| match res {
                        Ok((r, log)) if fix => app.hand_over(&format!("Fix CI: {}", short(&r.display_title, 36)), &r.fix_prompt(&log)),
                        Ok((r, log)) => app.show_text(&format!("ci-{}.log", r.database_id), &log),
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            "url" => self.browse(arg),
            "port" => {
                let Some(p) = self.lists.ports.get(n) else { return };
                let Some(pid) = p.listener.pid else { return };
                let lines = vec![Line::from(format!(":{} {} (pid {pid})", p.listener.port, p.listener.process)), Line::styled(short(&p.listener.command, 70), self.dim())];
                self.ask(t.text("ports.stop"), lines, (t.text("ports.yes"), t.text("trust.no")), Confirm::StopPort(pid));
            }
            "stage-all" => self.git_job("notice.staged", cosmo_core::git_ops::stage_all),
            "file" => {
                let (cwd, files) = &self.lists.changes;
                let Some(f) = files.get(n).cloned() else { return };
                let path = cwd.join(&f.path);
                let mut items = vec![
                    MenuItem::new(t.text("changes.open"), String::new(), Some('e'), Run::Do(format!("open {}", path.display()))),
                    MenuItem::new(t.text("changes.diff"), String::new(), Some('d'), Run::Do(format!("diff {n}"))),
                ];
                if f.staged() {
                    items.push(MenuItem::new(t.text("changes.unstage"), String::new(), Some('u'), Run::Do(format!("unstage {n}"))));
                } else {
                    items.push(MenuItem::new(t.text("changes.stage"), String::new(), Some('s'), Run::Do(format!("stage {n}"))));
                }
                items.push(MenuItem { danger: true, ..MenuItem::new(t.text("changes.discard"), t.text("changes.discard_about"), Some('x'), Run::Do(format!("discard {n}"))) });
                self.m.menu = Some(Menu::new(f.path.clone(), items, None));
            }
            "stage" | "unstage" | "diff" | "discard" => {
                let (cwd, files) = self.lists.changes.clone();
                let Some(f) = files.get(n).cloned() else { return };
                match verb {
                    "stage" => self.git_job("notice.staged", move |_| cosmo_core::git_ops::stage(&cwd, std::slice::from_ref(&f.path))),
                    "unstage" => self.git_job("notice.unstaged", move |_| cosmo_core::git_ops::unstage(&cwd, std::slice::from_ref(&f.path))),
                    "discard" => {
                        let lines = vec![Line::from(f.path.clone()), Line::styled(t.text("changes.discard_about"), self.dim())];
                        self.ask(t.text("changes.discard"), lines, (t.text("changes.discard_yes"), t.text("trust.no")), Confirm::Discard { cwd, path: f.path });
                    }
                    _ => {
                        let untracked = f.code == "??";
                        let out = if untracked {
                            std::process::Command::new("git").args(["diff", "--no-index", "--", "/dev/null", &f.path]).current_dir(&cwd).output()
                        } else {
                            std::process::Command::new("git").args(["diff", "HEAD", "--", &f.path]).current_dir(&cwd).output()
                        };
                        match out {
                            Ok(o) => {
                                let name = format!("{}.diff", f.path);
                                self.show_text(&name, &String::from_utf8_lossy(&o.stdout));
                            }
                            Err(e) => self.m.say(Level::Err, format!("git diff: {e}")),
                        }
                    }
                }
            }
            _ => _ = self.act_extra(verb, arg),
        }
    }

    /// A question answered yes, for the features' questions.
    pub(super) fn confirmed_feature(&mut self, c: Confirm) {
        let t = self.t.clone();
        match c {
            Confirm::Approve(id) => self.answer(&id, cosmo_core::session::APPROVE),
            Confirm::DropWorktree { path, force } => {
                let Some(l) = self.live.as_ref() else { return };
                let (root, cfg) = (l.e.root().to_path_buf(), cosmo_core::git::worktree_config(&l.e.ws.store));
                self.m.sel_worktree = None;
                self.m.say(Level::Info, t.text("notice.working"));
                self.background(
                    move || cosmo_core::worktrees::remove(&root, &path, &cfg, force, false).map(|r| (path, r)),
                    |app, r| match r {
                        Ok((path, removed)) => {
                            if let Some(l) = app.live.as_ref() {
                                _ = cosmo_core::worktree_meta::forget(&l.e.ws.store, &path);
                            }
                            let kept = removed.branch_kept.map(|b| format!(" ({b} kept)")).unwrap_or_default();
                            app.m.say(Level::Ok, format!("{}{kept}", app.t.text("notice.worktree_dropped")));
                            if let Some(l) = app.live.as_mut() {
                                l.refresh_worktrees();
                            }
                        }
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            Confirm::Discard { cwd, path } => self.git_job("notice.discarded", move |_| cosmo_core::git_ops::discard(&cwd, &path)),
            Confirm::StopPort(pid) => match cosmo_core::ports::stop(pid) {
                Ok(()) => self.m.say(Level::Ok, t.text("notice.stopped")),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            other => self.confirmed_extra(other),
        }
    }

    /// The question answered no (an approval is denied).
    pub(super) fn declined_feature(&mut self, c: &Confirm) {
        if let Confirm::Approve(id) = c {
            self.answer(id, cosmo_core::session::DENY);
        }
        self.declined_extra(c);
    }

    fn answer(&mut self, id: &str, reply: &str) {
        let Some(l) = self.live.as_mut() else { return };
        match l.e.orch.answer(id, reply) {
            Ok(()) => self.m.say(Level::Ok, self.t.text("notice.answered")),
            Err(e) => self.m.say(Level::Err, format!("{e:#}")),
        }
    }

    /// The command line was asking for something else than a command.
    pub(super) fn pending_line(&mut self, p: Pending, line: &str) {
        match p {
            Pending::Reply(id) => {
                if !line.trim().is_empty() {
                    self.answer(&id, line.trim());
                }
            }
            Pending::Extra(ask) => self.answered_line(ask, line),
            Pending::Sheet(ask) => self.sheet_line(ask, line),
        }
    }
}

/// A bar `width` cells long, `percent` full.
fn meter(percent: f64, width: usize) -> String {
    let full = ((percent.clamp(0., 100.) / 100.) * width as f64).round() as usize;
    format!("{}{}", "█".repeat(full), "░".repeat(width - full))
}
