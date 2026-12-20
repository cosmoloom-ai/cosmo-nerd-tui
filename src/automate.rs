//! Scheduled automations ([`cosmo_core::automations`]) of the workspace
//! this TUI has open, the way the desktop app runs them: every few seconds
//! what is due starts (after its precheck, off this thread), runs are
//! recorded, and a dispatched run is done when its session finished.
//!
//! A workspace is open in one Cosmo at a time (the TUI announces it on the
//! control socket, so the desktop app leaves its automations alone).
//! Run now (`:automations`, `cosmo automation run`) starts at once and
//! skips the precheck.

use crate::core::engine::Engine;
use crate::theme::Theme;
use cosmo_core::automations::{self, Automation, Book, Due, PrecheckResult, Run, RunStatus, Trigger, WorkspaceMode, extra_args};
use cosmo_core::crew::Seat;
use cosmo_core::model::now;
use cosmo_core::orchestrator::{RunSpec, RunState};
use cosmo_core::providers::{Effort, Permission};
use cosmo_core::tasks::Placement;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// How often the schedule is looked at.
const PASS: Duration = Duration::from_secs(5);
/// A dispatched run whose session went idle this long after it started is done.
const SETTLE_SECS: i64 = 10;

#[derive(Default)]
pub struct Scheduler {
    last: Option<Instant>,
    /// Runs waiting on their precheck.
    prechecks: Vec<(String, Receiver<PrecheckResult>)>,
    /// Look at the schedule on the next frame (after an edit).
    pub kick: bool,
}

/// One folder, however it is spelled.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    cosmo_core::git::same_path(a, b) || (cosmo_core::git::inside(a, b) && cosmo_core::git::inside(b, a))
}

/// What a dispatched run's session is doing.
struct Session {
    id: String,
    state: RunState,
    starting: bool,
}

enum Start {
    Dispatch(Automation, Run),
    Precheck(Automation, Run),
}

/// Why a slot cannot start: the last run of it still starts or works.
fn busy(b: &Book, id: &str) -> Option<&'static str> {
    let runs = b.runs_of(id);
    if runs.iter().any(|r| r.status == RunStatus::Pending) {
        Some("auto.err_queued")
    } else if runs.iter().any(|r| r.status == RunStatus::Dispatched) {
        Some("auto.err_still_running")
    } else {
        None
    }
}

/// Dispatched runs of `root` whose session finished (or is gone) are completed.
fn settle(b: &mut Book, root: &Path, sessions: &[Session], now: i64, t: &Theme) {
    let open: Vec<String> = b.runs.iter().filter(|r| r.status == RunStatus::Dispatched && b.get(&r.automation_id).is_some_and(|a| same_folder(&a.workspace, root))).map(|r| r.id.clone()).collect();
    for id in open {
        let Some(r) = b.run_mut(&id) else { continue };
        let info = r.session.as_ref().and_then(|sid| sessions.iter().find(|i| &i.id == sid));
        let settled = r.dispatched_at.is_some_and(|at| now - at >= SETTLE_SECS);
        let done = match info {
            None => true,
            Some(i) if !i.state.is_live() => true,
            Some(i) => i.state == RunState::Idle && !i.starting && settled,
        };
        if done {
            r.status = RunStatus::Completed;
            r.finished_at = Some(now);
            if info.is_some_and(|i| i.state == RunState::Failed) {
                r.error = Some(t.text("auto.err_agent_failed"));
            }
        }
    }
}

/// Record how a run ended, or that it started (`started`: its session and folder).
fn finish(run_id: &str, status: RunStatus, error: String, started: Option<(String, PathBuf)>) {
    let at = now();
    let written = automations::update(|b| {
        if let Some(r) = b.run_mut(run_id) {
            r.status = status;
            if !error.is_empty() {
                r.error = Some(error.clone());
            }
            match &started {
                Some((session, cwd)) => {
                    r.session = Some(session.clone());
                    r.cwd = Some(cwd.clone());
                    r.dispatched_at = Some(at);
                }
                None => r.finished_at = Some(at),
            }
        }
    });
    if let Err(e) = written {
        cosmo_core::store::log_warn(&format!("automations: {e:#}"));
    }
}

/// Starts the agent of `a` (or tells its last session, when it reuses one
/// that still runs): the session and its folder.
fn start_session(e: &mut Engine, book: &Book, a: &Automation, t: &Theme) -> Result<(String, PathBuf), String> {
    let parsed = extra_args::parse(a.agent, &a.extra_args)?;
    if cosmo_core::providers::detect::installed(a.agent) == Some(false) {
        return Err(t.text_with("auto.err_not_installed", &|k| (k == "agent").then(|| a.agent.label().to_string())));
    }
    if a.workspace_mode == WorkspaceMode::Existing && !a.folder().is_dir() {
        return Err(t.text_with("auto.err_folder", &|k| (k == "path").then(|| a.folder().display().to_string())));
    }
    if a.reuse_session {
        let previous: Vec<String> = book.runs_of(&a.id).into_iter().filter_map(|r| r.session.clone()).collect();
        let runs = e.orch.runs();
        if let Some(info) = previous.iter().find_map(|id| runs.iter().find(|r| &r.id == id && r.state.is_live())) {
            let (id, cwd) = (info.id.clone(), info.cwd.clone());
            e.orch.send_to_session(&id, &a.prompt).map_err(|e| e.to_string())?;
            return Ok((id, cwd));
        }
    }
    let seat = Seat { role: "agent".into(), agent: a.agent, model: if a.model.is_empty() { "default".into() } else { a.model.clone() }, effort: Effort::Default, permission: Permission::Inherit, instructions: String::new() };
    let (placement, cwd) = match a.workspace_mode {
        WorkspaceMode::Existing => (Placement::Main, Some(a.folder())),
        WorkspaceMode::NewPerRun => (Placement::Worktree, None),
    };
    let spec = RunSpec { title: a.name.clone(), prompt: a.prompt.clone(), seat, placement, cwd, is_leader: true, plain: true, ..RunSpec::default() };
    let id = e.orch.start_with_args(spec, parsed.args);
    let cwd = e.orch.runs().into_iter().find(|r| r.id == id).map(|r| r.cwd).unwrap_or_else(|| a.folder());
    Ok((id, cwd))
}

fn dispatch(e: &mut Engine, a: &Automation, run: &Run, t: &Theme) -> Result<String, String> {
    let book = automations::load();
    match start_session(e, &book, a, t) {
        Ok((session, cwd)) => {
            finish(&run.id, RunStatus::Dispatched, String::new(), Some((session.clone(), cwd)));
            Ok(session)
        }
        Err(why) => {
            finish(&run.id, RunStatus::DispatchFailed, why.clone(), None);
            Err(why)
        }
    }
}

impl Scheduler {
    /// One look at the schedule; what to tell the user.
    pub fn tick(&mut self, e: &mut Engine, t: &Theme) -> Vec<String> {
        let mut said = self.poll_prechecks(e, t);
        if !(self.kick || self.last.is_none_or(|l| l.elapsed() >= PASS)) {
            return said;
        }
        self.kick = false;
        self.last = Some(Instant::now());
        let root = e.root().to_path_buf();
        let book = automations::load();
        let mine = |ws: &Path| same_folder(ws, &root);
        if !book.automations.iter().any(|a| mine(&a.workspace)) {
            return said;
        }
        let now = now();
        let waiting: Vec<String> = self.prechecks.iter().map(|(id, _)| id.clone()).collect();
        let stale_of = |b: &Book| -> Vec<String> {
            b.runs.iter().filter(|r| r.status == RunStatus::Pending && !waiting.contains(&r.id)).filter(|r| b.get(&r.automation_id).is_some_and(|a| mine(&a.workspace))).map(|r| r.id.clone()).collect()
        };
        let sessions: Vec<Session> = e.runs().into_iter().map(|r| Session { id: r.id, state: r.state, starting: r.starting }).collect();
        let settles = book.runs.iter().any(|r| r.status == RunStatus::Dispatched) && {
            let mut probe = book.clone();
            settle(&mut probe, &root, &sessions, now, t);
            probe != book
        };
        let due = book.automations.iter().any(|a| mine(&a.workspace) && automations::due(a, now) != Due::NotDue);
        if !(settles || due || !stale_of(&book).is_empty()) {
            return said;
        }
        let mut starts = vec![];
        let written = automations::update(|b| {
            // Runs left waiting by a Cosmo that closed during their precheck.
            for id in stale_of(b) {
                if let Some(r) = b.run_mut(&id) {
                    r.status = RunStatus::DispatchFailed;
                    r.error = Some(t.text("auto.err_closed"));
                    r.finished_at = Some(now);
                }
            }
            settle(b, &root, &sessions, now, t);
            let ids: Vec<String> = b.automations.iter().filter(|a| mine(&a.workspace)).map(|a| a.id.clone()).collect();
            for id in ids {
                let Some(a) = b.get(&id).cloned() else { continue };
                let due = automations::due(&a, now);
                match due {
                    Due::NotDue => continue,
                    Due::Advance => {}
                    Due::Missed(slot) => {
                        b.skip(&a, slot, RunStatus::SkippedMissed, &t.text("auto.err_missed"), now);
                    }
                    Due::Run(slot) => match busy(b, &a.id) {
                        Some(why) => {
                            b.skip(&a, slot, RunStatus::SkippedUnavailable, &t.text(why), now);
                        }
                        None => {
                            let run = b.new_run(&a, slot, Trigger::Scheduled, now);
                            starts.push(if a.precheck.is_some() { Start::Precheck(a.clone(), run) } else { Start::Dispatch(a.clone(), run) });
                        }
                    },
                }
                if let Some(m) = b.automations.iter_mut().find(|m| m.id == id) {
                    if matches!(due, Due::Run(_)) {
                        m.last_run_at = Some(now);
                    }
                    m.advance(now);
                }
            }
        });
        if let Err(err) = written {
            cosmo_core::store::log_warn(&format!("automations: {err:#}"));
            return said;
        }
        for st in starts {
            match st {
                Start::Dispatch(a, run) => match dispatch(e, &a, &run, t) {
                    Ok(_) => said.push(t.text_with("auto.started", &|k| (k == "name").then(|| a.name.clone()))),
                    Err(why) => said.push(format!("{}: {why}", a.name)),
                },
                Start::Precheck(a, run) => self.start_precheck(&a, &run, t),
            }
        }
        said
    }

    fn start_precheck(&mut self, a: &Automation, run: &Run, t: &Theme) {
        let Some(p) = a.precheck.clone() else { return };
        let cwd = match a.workspace_mode {
            WorkspaceMode::Existing => a.folder(),
            WorkspaceMode::NewPerRun => a.workspace.clone(),
        };
        if !cwd.is_dir() {
            finish(&run.id, RunStatus::DispatchFailed, t.text_with("auto.err_folder", &|k| (k == "path").then(|| cwd.display().to_string())), None);
            return;
        }
        let workspace = a.workspace.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let env = cosmo_core::project_env::resolve(&workspace);
            _ = tx.send(automations::precheck::run(&p.command, &cwd, &env, p.timeout_secs));
        });
        self.prechecks.push((run.id.clone(), rx));
    }

    fn poll_prechecks(&mut self, e: &mut Engine, t: &Theme) -> Vec<String> {
        let mut done = vec![];
        self.prechecks.retain(|(id, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((id.clone(), Some(r)));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                done.push((id.clone(), None));
                false
            }
        });
        let mut said = vec![];
        for (run_id, result) in done {
            let mut go: Option<(Automation, Run)> = None;
            let written = automations::update(|b| {
                let a = b.runs.iter().find(|r| r.id == run_id).and_then(|r| b.get(&r.automation_id).cloned());
                if let (Some(a), Some(r)) = (a, b.run_mut(&run_id)) {
                    match &result {
                        Some(res) if res.passed() => {
                            r.precheck = Some(res.clone());
                            go = Some((a, r.clone()));
                        }
                        Some(res) => {
                            r.precheck = Some(res.clone());
                            r.status = RunStatus::SkippedPrecheck;
                            r.error = Some(res.failure());
                            r.finished_at = Some(now());
                        }
                        None => {
                            r.status = RunStatus::DispatchFailed;
                            r.error = Some(t.text("auto.err_precheck_lost"));
                            r.finished_at = Some(now());
                        }
                    }
                }
            });
            if let Err(err) = written {
                cosmo_core::store::log_warn(&format!("automations: {err:#}"));
            }
            if let Some((a, r)) = go {
                match dispatch(e, &a, &r, t) {
                    Ok(_) => said.push(t.text_with("auto.started", &|k| (k == "name").then(|| a.name.clone()))),
                    Err(why) => said.push(format!("{}: {why}", a.name)),
                }
            }
        }
        said
    }
}

/// Run now (and Rerun): starts at once, paused or not, without the
/// precheck. The new run, with its session.
pub fn run_now(e: &mut Engine, t: &Theme, id: &str, rerun_of: Option<&str>) -> Result<Run, String> {
    let at = now();
    let created = automations::update(|b| {
        let a = b.get(id).cloned()?;
        let mut run = b.new_run(&a, at, Trigger::Manual, at);
        run.rerun_of = rerun_of.map(str::to_string);
        if let Some(r) = b.run_mut(&run.id) {
            r.rerun_of = run.rerun_of.clone();
        }
        Some((a, run))
    })
    .map_err(|e| e.to_string())?;
    let Some((a, run)) = created else {
        return Err(t.text_with("auto.err_no_such", &|k| (k == "id").then(|| id.to_string())));
    };
    if !same_folder(&a.workspace, e.root()) {
        let why = t.text("auto.err_other_workspace");
        finish(&run.id, RunStatus::DispatchFailed, why.clone(), None);
        return Err(why);
    }
    let session = dispatch(e, &a, &run, t)?;
    let mut done = automations::load().run(&run.id).cloned().unwrap_or(run);
    done.session = Some(session);
    Ok(done)
}
