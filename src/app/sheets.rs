//! The Project tab and Settings, as sheets ([`crate::ui::sheet`]).
//!
//! Project: the Plan (Manifest, Intent, Requirements, the design steps,
//! Tasks), API contracts, memory, skills and notes, from the workspace's
//! `.cosmo` files, the same ones the desktop app reads and writes. The
//! agent's work (questions, intent, requirements, tasks, a step's diagrams
//! and documents) runs off the UI thread with the default agent.
//!
//! Settings: this TUI's (`config.toml`, written without losing its comments)
//! and Cosmo's own (`config.json`, shared with the desktop app).

use super::App;
use super::features::Pending;
use crate::config::Config;
use crate::ui::model::{Level, Menu, Tab};
use crate::ui::sheet::{Kind, NavRow, Row, Sheet};
use cosmo_core::config::AppConfig;
use cosmo_core::i18n::t as tr;
use cosmo_core::manifest::{self, Group, Level as Firm, Manifest, Preset};
use cosmo_core::pipeline::{self, Fresh, Job, Need, Priority, ProjectType, Requirement, Step};
use cosmo_core::workspace::Workspace;
use std::collections::VecDeque;
use std::time::Instant;

/// What the command line asks for a sheet.
#[derive(Clone, Debug)]
pub enum Ask {
    /// A setting typed in: `editor`, `prefix`, `key <section.action>`.
    Setting(String),
    ReqAdd,
    ReqEdit(String),
    /// A new note's name (memory, or your own notes).
    NoteNew { memory: bool },
    /// A project's folder (Manifest).
    ProjectAdd,
    /// What the project is, for the agent's questions.
    Idea,
    /// The answer to question `n` of the interview.
    Answer(usize),
}

/// What the Project tab keeps between frames that its rows do not show.
#[derive(Default)]
pub struct ProjectState {
    /// Manifest: whose rules are shown (`None`: the workspace's).
    scope: manifest::Scope,
    /// API contracts: the open file.
    contract: Option<String>,
    /// Read last (the rows follow the files every few seconds).
    read: Option<Instant>,
    /// The agent is at work for the Plan.
    busy: bool,
}

/// The Project tab's list: (id, depth, glyph).
const NAV: &[(&str, u16, &str)] = &[
    ("plan", 0, "project"),
    ("manifest", 1, ""),
    ("intent", 1, ""),
    ("requirements", 1, ""),
    ("step.architecture", 1, ""),
    ("step.database", 1, ""),
    ("step.api", 1, ""),
    ("step.ui", 1, ""),
    ("step.docs", 1, ""),
    ("tasks", 1, ""),
    ("diagrams", 0, "diagram"),
    ("contracts", 0, "code"),
    ("screens", 0, "screen"),
    ("memory", 0, "folder"),
    ("skills", 0, "star"),
    ("notes", 0, "info"),
];

fn step_of(id: &str) -> Option<Step> {
    Some(match id {
        "step.architecture" => Step::Architecture,
        "step.database" => Step::Database,
        "step.api" => Step::Api,
        "step.ui" => Step::UiDesign,
        "step.docs" => Step::Documents,
        _ => return None,
    })
}

fn nav_id(s: Step) -> &'static str {
    match s {
        Step::Architecture => "step.architecture",
        Step::Database => "step.database",
        Step::Api => "step.api",
        Step::UiDesign => "step.ui",
        Step::Documents => "step.docs",
    }
}

/// Settings' list: (id, glyph).
const SETTINGS: &[(&str, &str)] = &[("appearance", "theme"), ("agents", "agent"), ("crews", "rocket"), ("background", "cpu"), ("editor", "neovim"), ("keys", "keyboard"), ("connections", "planet"), ("files", "folder")];

/// Settings' choices of a number: (value, how it reads).
const FPS: &[u32] = &[6, 8, 10, 12, 15, 20, 24, 30, 60];
const HOLD_SECS: &[u32] = &[0, 15, 30, 60, 120, 300];
const HIBERNATE_MINS: &[u32] = &[0, 15, 30, 60, 120, 240];

/// The next (or, `back`, the one before) of `all` after `cur`.
fn cycle<T: PartialEq + Clone>(all: &[T], cur: &T, back: bool) -> T {
    let i = all.iter().position(|x| x == cur).unwrap_or(0) as isize;
    let n = all.len().max(1) as isize;
    all[((i + if back { -1 } else { 1 }).rem_euclid(n)) as usize].clone()
}

fn short(text: &str, max: usize) -> String {
    cosmo_core::session::history::one_line(text, max)
}

impl App {
    /// A text with its `{placeholders}`; with `n` = 1, its `_one` form.
    pub(super) fn text_n(&self, key: &str, vars: &[(&str, String)]) -> String {
        let var = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        match var("n").and_then(|n| n.parse::<usize>().ok()) {
            Some(n) => self.t.text_n(key, n, &var),
            None => self.t.text_with(key, &var),
        }
    }

    /// A setting row's text, asked on the command line.
    pub(super) fn sheet_ask_setting(&mut self, prompt: String, start: &str, id: &str) {
        self.sheet_ask(prompt, start, Ask::Setting(id.to_string()));
    }

    fn sheet_ask(&mut self, prompt: String, start: &str, ask: Ask) {
        self.m.prompt = Some(prompt);
        self.m.cmdline = Some(start.to_string());
        self.pending = Some(Pending::Sheet(ask));
    }

    /// The workspace; in the preview, None and a word that nothing is kept.
    fn ws(&mut self) -> Option<Workspace> {
        let w = self.live.as_ref().map(|l| l.e.ws.clone());
        if w.is_none() {
            self.m.say(Level::Info, self.t.text("settings.preview"));
        }
        w
    }

    // ---- the Project tab ------------------------------------------------------------

    /// The Project tab's rows again, from the files (every few seconds
    /// while it is open, and after each change).
    pub(super) fn project_tick(&mut self) {
        if self.m.tab != Tab::Project || self.live.is_none() {
            return;
        }
        if self.proj.read.is_none_or(|r| r.elapsed().as_secs() >= 3) {
            self.project_refresh();
        }
    }

    pub(super) fn project_refresh(&mut self) {
        let Some(w) = self.live.as_ref().map(|l| l.e.ws.clone()) else { return };
        self.proj.read = Some(Instant::now());
        let store = &w.store;
        let st = pipeline::state(store);
        let man = manifest::load(store);
        let reqs = pipeline::requirements(store);
        let tasks = cosmo_core::tasks::load(store);
        let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        let fresh_mark = |f: Fresh| match f {
            Fresh::New => String::new(),
            Fresh::UpToDate => "✓".to_string(),
            Fresh::Update => "↻".to_string(),
        };
        let mut nav = vec![];
        for (id, depth, icon) in NAV {
            let label = self.t.text(&format!("project.{id}"));
            let count = match *id {
                "manifest" => count(man.active_count()),
                "intent" => if pipeline::intent(store).trim().is_empty() { String::new() } else { "✓".into() },
                "requirements" => count(reqs.len()),
                "tasks" => count(tasks.len()),
                "diagrams" => count(self.m.diagrams.len()),
                "screens" => count(self.m.screens.len()),
                "contracts" => count(cosmo_core::contracts::list(&w.root).len()),
                "memory" => count(cosmo_core::memory::list(store).len()),
                "notes" => count(cosmo_core::memory::list_in(&store.notes_dir()).len()),
                id => match step_of(id) {
                    Some(s) if st.step(s).ran_at > 0 => fresh_mark(pipeline::step_fresh(store, &st, s)),
                    _ => String::new(),
                },
            };
            nav.push(NavRow { id: id.to_string(), label, depth: *depth, icon, count });
        }
        let sh = &mut self.m.project;
        sh.title = self.t.text("project.title");
        sh.nav = nav;
        sh.busy = sh.busy.take().filter(|_| self.proj.busy);
        let (rows, keys) = self.project_rows(&w);
        self.m.project.keys = keys;
        self.m.project.set_rows(rows);
    }

    fn project_rows(&self, w: &Workspace) -> (Vec<Row>, Vec<(&'static str, String)>) {
        let t = &self.t;
        let store = &w.store;
        let k = |a: &'static str, key: &str| (a, t.text(key));
        let id = self.m.project.nav_id().to_string();
        let mut rows = vec![];
        let mut keys = vec![];
        match id.as_str() {
            "plan" => {
                rows.push(Row::text(t.text("project.plan_about")).tone("dim"));
                let st = pipeline::state(store);
                let fresh = |f: Fresh, made: &str| match f {
                    Fresh::New => (t.text("project.not_yet"), "faint"),
                    Fresh::UpToDate => (made.to_string(), "ok"),
                    Fresh::Update => (t.text("project.update"), "warn"),
                };
                let man = manifest::load(store);
                let m_val = if man.in_use() { (self.text_n("project.rules_n", &[("n", man.active_count().to_string())]), "ok") } else { (t.text("project.not_yet"), "faint") };
                rows.push(Row::item("go:manifest", t.text("project.manifest"), m_val.0, t.text("project.manifest_about")).tone(m_val.1));
                let intent = pipeline::intent(store);
                let i_val = if intent.trim().is_empty() { (t.text("project.not_yet"), "faint") } else { (t.text("project.written"), "ok") };
                rows.push(Row::item("go:intent", t.text("project.intent"), i_val.0, t.text("project.intent_about")).tone(i_val.1));
                let n = pipeline::requirements(store).len().to_string();
                let r = fresh(pipeline::requirements_fresh(store, &st), &n);
                rows.push(Row::item("go:requirements", t.text("project.requirements"), r.0, t.text("project.requirements_about")).tone(r.1));
                for s in Step::ALL {
                    let on = st.step(s).enabled;
                    let (v, tone) = if !on { (t.text("project.step_off"), "faint") } else { fresh(pipeline::step_fresh(store, &st, s), &t.text("project.made")) };
                    rows.push(Row::item(&format!("go:{}", nav_id(s)), t.text(&format!("project.{}", nav_id(s))), v, t.text(&format!("project.{}_about", nav_id(s)))).tone(tone));
                }
                let n = cosmo_core::tasks::load(store).len().to_string();
                let r = fresh(pipeline::tasks_fresh(store, &st), &n);
                rows.push(Row::item("go:tasks", t.text("project.tasks"), r.0, t.text("project.tasks_about")).tone(r.1));
                keys.push(k("pick", "project.key_open"));
            }
            "manifest" => {
                let man = manifest::load(store);
                let scope = self.proj.scope.filter(|i| *i < man.projects.len());
                rows.push(Row::text(t.text("project.manifest_about")).tone("dim"));
                rows.push(Row::heading(t.text("project.rules_for")));
                let scope_name = match scope {
                    Some(i) => format!("{} ({})", man.projects[i].name, man.projects[i].paths.join(", ")),
                    None => t.text("project.workspace"),
                };
                rows.push(Row::choice("scope", t.text("project.scope"), scope_name, t.text("project.scope_about")));
                rows.push(Row::heading(t.text("project.presets")));
                let presets = man.scope_presets(scope);
                for p in Preset::ALL {
                    rows.push(Row::toggle(&format!("preset:{}", p.key()), tr(p.key()), presets.contains(&p), t.text("project.preset_about")));
                }
                rows.push(Row::heading(t.text("project.projects")));
                if man.projects.is_empty() {
                    rows.push(Row::text(t.text("project.no_projects")).tone("faint"));
                }
                for (i, p) in man.projects.iter().enumerate() {
                    let presets: Vec<String> = p.presets.iter().map(|x| tr(x.key())).collect();
                    rows.push(Row::item(&format!("project:{i}"), format!("{}  {}", p.name, p.paths.join(", ")), presets.join(", "), t.text("project.project_about")));
                }
                rows.push(Row::button("project-add", t.text("project.project_add"), t.text("project.project_add_about")));
                rows.push(Row::button("detect", t.text("project.detect"), t.text("project.detect_about")));
                let offered = man.offered(scope);
                for g in Group::ALL {
                    let rules: Vec<_> = offered.iter().filter(|r| r.group == g).collect();
                    if rules.is_empty() {
                        continue;
                    }
                    rows.push(Row::heading(tr(g.key())));
                    for r in rules {
                        let c = man.choice_in(scope, r.code);
                        let (v, tone) = match (c.enabled, c.level) {
                            (false, _) => (t.text("project.rule_off"), "faint"),
                            (true, Firm::Required) => (t.text("project.rule_required"), "accent"),
                            (true, Firm::Recommended) => (t.text("project.rule_recommended"), "ok"),
                        };
                        rows.push(Row::choice(&format!("rule:{}", r.code), r.title, v, format!("{} — {}", r.code, r.summary)).tone(tone));
                    }
                }
                if man.in_use() {
                    rows.push(Row::heading(""));
                    rows.push(Row::button("clear", t.text("project.manifest_clear"), t.text("project.manifest_clear_about")).danger());
                }
                keys.extend([k("pick", "project.key_change"), k("add", "project.key_add_project"), k("delete", "project.key_delete")]);
            }
            "intent" => {
                let i = pipeline::interview(store);
                if !i.questions.is_empty() {
                    rows.push(Row::heading(t.text("project.questions")));
                    rows.push(Row::text(short(&i.idea, 400)).tone("dim"));
                    for (n, q) in i.questions.iter().enumerate() {
                        let hint = if q.suggestion.is_empty() { String::new() } else { self.text_n("project.suggestion", &[("text", q.suggestion.clone())]) };
                        rows.push(Row::input(&format!("answer:{n}"), q.question.clone(), q.answer.clone(), hint));
                    }
                    rows.push(Row::button("intent-write", self.text_n("project.intent_write", &[("agent", self.agent_name())]), t.text("project.intent_write_about")));
                    rows.push(Row::button("intent-drop", t.text("project.interview_drop"), String::new()).danger());
                    keys.extend([k("pick", "project.key_answer"), k("make", "project.key_write_intent")]);
                } else {
                    let text = pipeline::intent(store);
                    if text.trim().is_empty() {
                        rows.push(Row::text(t.text("project.intent_empty")).tone("faint"));
                    } else {
                        for l in text.lines() {
                            rows.push(Row::text(l.to_string()));
                        }
                    }
                    rows.push(Row::heading(""));
                    rows.push(Row::button("intent-ask", self.text_n("project.intent_ask", &[("agent", self.agent_name())]), t.text("project.intent_ask_about")));
                    rows.push(Row::button("intent-edit", t.text("project.intent_edit"), crate::theme::user::pretty(&store.path("intent.md"))));
                    keys.extend([k("make", "project.key_ask"), k("edit", "project.key_edit_nvim")]);
                }
            }
            "requirements" => {
                let reqs = pipeline::requirements(store);
                if pipeline::requirements_fresh(store, &pipeline::state(store)) == Fresh::Update {
                    rows.push(Row::text(t.text("project.reqs_stale")).tone("warn"));
                }
                if reqs.is_empty() {
                    rows.push(Row::text(t.text("project.reqs_empty")).tone("faint"));
                }
                for p in Priority::ALL {
                    let of: Vec<&Requirement> = reqs.iter().filter(|r| r.priority == p).collect();
                    if of.is_empty() {
                        continue;
                    }
                    rows.push(Row::heading(tr(p.key())));
                    for r in of {
                        rows.push(Row::item(&format!("req:{}", r.id), format!("{}  {}", r.id, r.text), tr(r.kind.key()), r.acceptance.clone()));
                    }
                }
                rows.push(Row::heading(""));
                rows.push(Row::button("reqs-make", self.text_n("project.reqs_make", &[("agent", self.agent_name())]), t.text("project.reqs_make_about")));
                keys.extend([k("make", "project.key_write"), k("add", "project.key_add"), k("edit", "project.key_edit"), k("pick", "project.key_priority"), k("delete", "project.key_delete")]);
            }
            "tasks" => {
                let tasks = cosmo_core::tasks::load(store);
                if pipeline::tasks_fresh(store, &pipeline::state(store)) == Fresh::Update {
                    rows.push(Row::text(t.text("project.tasks_stale")).tone("warn"));
                }
                if tasks.is_empty() {
                    rows.push(Row::text(t.text("project.tasks_empty")).tone("faint"));
                }
                for s in cosmo_core::tasks::TaskStatus::ALL {
                    let of: Vec<_> = tasks.iter().filter(|x| x.status == s).collect();
                    if of.is_empty() {
                        continue;
                    }
                    rows.push(Row::heading(tr(s.key())));
                    for x in of {
                        let reqs = x.requirements.join(" ");
                        rows.push(Row::item(&format!("task:{}", x.id), x.title.clone(), reqs, short(&x.detail, 300)));
                    }
                }
                rows.push(Row::heading(""));
                rows.push(Row::button("tasks-make", self.text_n("project.tasks_make", &[("agent", self.agent_name())]), t.text("project.tasks_make_about")));
                keys.extend([k("pick", "project.key_start"), k("make", "project.key_write"), k("delete", "project.key_delete")]);
            }
            "diagrams" | "screens" => {
                let (n, about) = if id == "diagrams" { (self.m.diagrams.len(), "project.diagrams_about") } else { (self.m.screens.len(), "project.screens_about") };
                rows.push(Row::text(self.text_n(about, &[("n", n.to_string())])).tone("dim"));
                rows.push(Row::button("go-tab", t.text(&format!("project.{id}_open")), String::new()));
                keys.push(k("pick", "project.key_open"));
            }
            "contracts" => {
                let files = cosmo_core::contracts::list(&w.root);
                if files.is_empty() {
                    rows.push(Row::text(t.text("project.contracts_empty")).tone("faint"));
                }
                for f in &files {
                    let open = self.proj.contract.as_deref() == Some(f.rel.as_str());
                    rows.push(Row::item(&format!("file:{}", f.rel), format!("{} {}", if open { "▾" } else { "▸" }, f.rel), format!("{:?}", f.spec).to_lowercase(), String::new()));
                    if !open {
                        continue;
                    }
                    match cosmo_core::contracts::read(&w.root.join(&f.rel)) {
                        Ok((_, doc)) => {
                            let head = [doc.title.as_str(), doc.version.as_str(), doc.spec_version.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
                            rows.push(Row::text(format!("  {head}")).tone("dim"));
                            for sec in &doc.sections {
                                rows.push(Row::text(format!("  {}", sec.title)).tone("accent"));
                                for (i, op) in sec.ops.iter().enumerate() {
                                    let what = if op.summary.is_empty() { op.id.clone() } else { op.summary.clone() };
                                    rows.push(Row::item(&format!("op:{}:{i}", sec.title), format!("    {:<7}{}", op.method.to_uppercase(), op.path), short(&what, 50), op.description.clone()).tone(if op.deprecated { "faint" } else { "dim" }));
                                }
                            }
                        }
                        Err(e) => rows.push(Row::text(format!("  {e:#}")).tone("err")),
                    }
                }
                keys.extend([k("pick", "project.key_open"), k("edit", "project.key_edit_nvim")]);
            }
            "memory" | "notes" => {
                let memory = id == "memory";
                let dir = if memory { store.memory_dir() } else { store.notes_dir() };
                rows.push(Row::text(t.text(if memory { "project.memory_about" } else { "project.notes_about" })).tone("dim"));
                let notes = cosmo_core::memory::list_in(&dir);
                if notes.is_empty() {
                    rows.push(Row::text(t.text("project.notes_empty")).tone("faint"));
                }
                for n in notes {
                    let sum = cosmo_core::memory::summary(&n.body);
                    rows.push(Row::item(&format!("note:{}", n.name), n.name.clone(), short(&sum, 40), short(&n.body, 300)));
                }
                keys.extend([k("pick", "project.key_edit_nvim"), k("add", "project.key_add"), k("delete", "project.key_delete")]);
            }
            "skills" => {
                rows.push(Row::text(t.text("project.skills_about")).tone("dim"));
                let installed = cosmo_core::skill_places::global_installed();
                rows.push(Row::button("skills-install", t.text(if installed { "skills.update" } else { "skills.install" }), t.text("skills.about")));
                let mut all = cosmo_core::skills::built_in();
                all.extend(cosmo_core::skills::workspace(store));
                all.extend(cosmo_core::user_plugins::Home::user().skills());
                rows.push(Row::heading(t.text("project.skills_list")));
                for s in all {
                    let from = match &s.source {
                        cosmo_core::skills::SkillSource::BuiltIn => t.text("skills.built_in"),
                        cosmo_core::skills::SkillSource::Workspace => t.text("skills.workspace"),
                        cosmo_core::skills::SkillSource::Plugin(p) => p.clone(),
                    };
                    let file = s.dir.as_ref().map(|d| d.join("SKILL.md")).filter(|f| f.is_file()).map(|f| f.display().to_string()).unwrap_or_default();
                    rows.push(Row::item(&format!("skill:{file}"), s.name.clone(), from, s.description.clone()));
                }
                keys.push(k("pick", "project.key_read"));
            }
            id => {
                if let Some(s) = step_of(id) {
                    let st = pipeline::state(store);
                    let on = st.step(s).enabled;
                    rows.push(Row::text(t.text(&format!("project.{id}_about"))).tone("dim"));
                    rows.push(Row::toggle("step-on", t.text("project.step_use"), on, t.text("project.step_use_about")));
                    if on {
                        let ptype = pipeline::project_type(store, &w.root);
                        if s == Step::Architecture {
                            rows.push(Row::choice("ptype", t.text("project.ptype"), tr(ptype.key()), t.text("project.ptype_about")));
                        }
                        rows.push(Row::heading(t.text("project.step_makes")));
                        let picks = st.picks(s, ptype);
                        for o in pipeline::step_options(s, ptype) {
                            if o.need == Need::Unusual && !picks.iter().any(|p| p == o.id) {
                                continue;
                            }
                            let made = if pipeline::option_output(store, o.id).is_some() { format!(" · {}", t.text("project.made")) } else { String::new() };
                            let need = t.text(if o.need == Need::Recommended { "project.recommended" } else { "project.optional" });
                            rows.push(Row::toggle(&format!("opt:{}", o.id), format!("{}{made}", pipeline::option_label(o.id)), picks.iter().any(|p| p == o.id), format!("{need}: {}", pipeline::option_desc(o.id))));
                        }
                        let (note, tone) = match pipeline::step_fresh(store, &st, s) {
                            Fresh::New => (t.text("project.step_new"), "faint"),
                            Fresh::UpToDate => (t.text("project.step_fresh"), "ok"),
                            Fresh::Update => (t.text("project.step_stale"), "warn"),
                        };
                        rows.push(Row::heading(""));
                        rows.push(Row::text(note).tone(tone));
                        rows.push(Row::button("step-run", self.text_n("project.step_run", &[("agent", self.agent_name())]), t.text("project.step_run_about")));
                        keys.extend([k("pick", "project.key_switch"), k("make", "project.key_make"), k("edit", "project.key_open_made")]);
                    } else {
                        keys.push(k("pick", "project.key_switch"));
                    }
                }
            }
        }
        (rows, keys)
    }

    /// The default agent's name (it does the Plan's work).
    fn agent_name(&self) -> String {
        let kind = self.live.as_ref().map(|l| l.e.config.default_agent).unwrap_or(AppConfig::load().default_agent);
        kind.label().to_string()
    }

    /// A key of `[keys.sheet]` on the Project tab or in Settings.
    pub(super) fn sheet_action(&mut self, a: &str) {
        let settings = self.m.settings.is_some();
        let sh = if settings { self.m.settings.as_mut() } else { Some(&mut self.m.project) };
        let Some(sh) = sh else { return };
        let row_kind = sh.row().map(|r| r.kind.clone());
        let in_rows = sh.in_rows;
        match a {
            "up" => sh.step(-1),
            "down" => sh.step(1),
            "in" if !in_rows => {
                if !sh.enter_rows() {
                    return self.sheet_pick();
                }
            }
            "in" if row_kind == Some(Kind::Choice) => return self.sheet_change(false),
            "out" if in_rows && row_kind == Some(Kind::Choice) => return self.sheet_change(true),
            "out" | "back" if in_rows => sh.in_rows = false,
            "back" if settings => self.m.settings = None,
            "pick" => return self.sheet_pick(),
            "add" | "edit" | "delete" | "make" => return if settings { self.settings_key(a) } else { self.project_key(a) },
            _ => {}
        }
        self.sheet_moved();
    }

    /// The pick moved: the entry's rows follow the list on the left.
    fn sheet_moved(&mut self) {
        if let Some(s) = self.m.settings.as_mut() {
            if !s.in_rows {
                let rows = self.settings_rows();
                if let Some(s) = self.m.settings.as_mut() {
                    s.sel = 0;
                    s.set_rows(rows.0);
                    s.keys = rows.1;
                }
            }
            return;
        }
        if !self.m.project.in_rows {
            if self.live.is_some() {
                self.project_refresh();
            }
            self.m.project.sel = 0;
            let rows = std::mem::take(&mut self.m.project.rows);
            self.m.project.set_rows(rows);
        }
    }

    /// A click on the list on the left, or on a row.
    pub(super) fn sheet_click(&mut self, nav: Option<usize>, row: Option<usize>, double: bool) {
        let settings = self.m.settings.is_some();
        let sh = if settings { self.m.settings.as_mut() } else { Some(&mut self.m.project) };
        let Some(sh) = sh else { return };
        if let Some(i) = nav {
            sh.nav_sel = i.min(sh.nav.len().saturating_sub(1));
            sh.in_rows = false;
            self.sheet_moved();
            if double {
                self.sheet_action("in");
            }
            return;
        }
        if let Some(i) = row
            && sh.rows.get(i).is_some_and(Row::selectable)
        {
            let again = sh.in_rows && sh.sel == i;
            sh.sel = i;
            sh.in_rows = true;
            // A switch or a button works at once; other rows on a second click.
            let at_once = matches!(sh.rows[i].kind, Kind::Toggle(_) | Kind::Button | Kind::Choice);
            if at_once || again || double {
                self.sheet_pick();
            }
        }
    }

    fn sheet_pick(&mut self) {
        if self.m.settings.is_some() {
            return self.settings_pick();
        }
        if !self.m.project.in_rows {
            match self.m.project.nav_id() {
                "diagrams" => return self.m.set_tab(Tab::Diagrams),
                "screens" => return self.m.set_tab(Tab::Screens),
                _ => {
                    self.m.project.enter_rows();
                    return;
                }
            }
        }
        if self.live.is_none() {
            return;
        }
        self.project_pick();
    }

    /// A choice's next value (`back`: the one before).
    fn sheet_change(&mut self, back: bool) {
        if self.m.settings.is_some() {
            self.settings_change(back);
        } else {
            self.project_change(back);
        }
    }

    // ---- the Project tab's rows at work --------------------------------------------

    fn project_pick(&mut self) {
        let Some(w) = self.ws() else { return };
        let row = self.m.project.row().cloned();
        let Some(row) = row else { return };
        let id = row.id.clone();
        let (head, rest) = id.split_once(':').unwrap_or((id.as_str(), ""));
        match head {
            "go" => self.project_go(rest),
            "go-tab" => self.m.set_tab(if self.m.project.nav_id() == "diagrams" { Tab::Diagrams } else { Tab::Screens }),
            "scope" | "rule" | "ptype" => self.project_change(false),
            "preset" => {
                let mut m = manifest::load(&w.store);
                let scope = self.proj.scope.filter(|i| *i < m.projects.len());
                let mut ps = m.scope_presets(scope).to_vec();
                if let Some(p) = Preset::ALL.into_iter().find(|p| p.key() == rest) {
                    if let Some(i) = ps.iter().position(|x| *x == p) {
                        ps.remove(i);
                    } else {
                        ps.push(p);
                    }
                }
                m.set_presets(scope, &ps);
                self.save_manifest(&w, &m);
            }
            "project" => {
                self.proj.scope = rest.parse().ok();
                self.project_refresh();
            }
            "project-add" => self.sheet_ask(self.t.text("project.ask_folder"), "", Ask::ProjectAdd),
            "detect" => self.project_key("make"),
            "clear" => {
                let (yes, no) = (self.t.text("project.manifest_clear_yes"), self.t.text("menu.close"));
                self.ask(self.t.text("project.manifest_clear"), vec![ratatui::text::Line::from(self.t.text("project.manifest_clear_about"))], (yes, no), super::Confirm::ClearManifest);
            }
            "answer" => {
                let i: usize = rest.parse().unwrap_or(0);
                let start = row.value.clone();
                self.sheet_ask(row.label.clone(), &start, Ask::Answer(i));
            }
            "intent-ask" | "intent-write" | "reqs-make" | "tasks-make" | "step-run" | "skills-install" => self.project_key("make"),
            "intent-edit" => self.open_in_editor(&w.store.path("intent.md"), None),
            "intent-drop" => {
                _ = pipeline::clear_interview(&w.store);
                self.project_refresh();
            }
            "req" => {
                let r = pipeline::update_requirements(&w.store, |reqs| {
                    if let Some(r) = reqs.iter_mut().find(|r| r.id == rest) {
                        r.priority = cycle(&Priority::ALL, &r.priority, false);
                    }
                });
                self.done(r.map(|_| None));
            }
            "task" => self.act(&format!("task {rest}")),
            "file" => {
                self.proj.contract = if self.proj.contract.as_deref() == Some(rest) { None } else { Some(rest.to_string()) };
                self.project_refresh();
            }
            "op" => {}
            "note" => self.project_key("edit"),
            "skill" if !rest.is_empty() => self.open_in_editor(std::path::Path::new(rest), None),
            "step-on" => {
                if let Some(s) = step_of(self.m.project.nav_id()) {
                    let r = pipeline::update_state(&w.store, |st| {
                        let e = st.steps.entry(s).or_default();
                        e.enabled = !e.enabled;
                    });
                    self.done(r.map(|_| None));
                }
            }
            "opt" => {
                if let Some(s) = step_of(self.m.project.nav_id()) {
                    let ptype = pipeline::project_type(&w.store, &w.root);
                    let mut picks = pipeline::state(&w.store).picks(s, ptype);
                    match picks.iter().position(|p| p == rest) {
                        Some(i) => _ = picks.remove(i),
                        None => picks.push(rest.to_string()),
                    }
                    let r = pipeline::update_state(&w.store, |st| st.steps.entry(s).or_default().picks = Some(picks));
                    self.done(r.map(|_| None));
                }
            }
            _ => {}
        }
    }

    fn project_go(&mut self, nav: &str) {
        if let Some(i) = self.m.project.nav.iter().position(|n| n.id == nav) {
            self.m.project.nav_sel = i;
            self.m.project.in_rows = false;
            self.m.project.sel = 0;
            self.project_refresh();
            self.m.project.enter_rows();
        }
    }

    fn project_change(&mut self, back: bool) {
        let Some(w) = self.ws() else { return };
        let id = self.m.project.row_id().to_string();
        let (head, rest) = id.split_once(':').unwrap_or((id.as_str(), ""));
        match head {
            "scope" => {
                let n = manifest::load(&w.store).projects.len();
                let all: Vec<manifest::Scope> = std::iter::once(None).chain((0..n).map(Some)).collect();
                self.proj.scope = cycle(&all, &self.proj.scope, back);
                self.project_refresh();
            }
            "rule" => {
                let mut m = manifest::load(&w.store);
                let scope = self.proj.scope.filter(|i| *i < m.projects.len());
                let c = m.choice_in_mut(scope, rest);
                // Off, recommended, required.
                let states = [(false, Firm::Recommended), (true, Firm::Recommended), (true, Firm::Required)];
                let cur = if c.enabled { (true, c.level) } else { (false, Firm::Recommended) };
                let (on, level) = cycle(&states, &cur, back);
                c.enabled = on;
                c.level = level;
                self.save_manifest(&w, &m);
            }
            "ptype" => {
                let cur = pipeline::project_type(&w.store, &w.root);
                let next = cycle(&ProjectType::ALL, &cur, back);
                let r = pipeline::update_state(&w.store, |s| {
                    s.project_type = Some(next);
                    if let Some(st) = s.steps.get_mut(&Step::Architecture) {
                        st.picks = None;
                    }
                });
                self.done(r.map(|_| None));
            }
            _ => {}
        }
    }

    fn save_manifest(&mut self, w: &Workspace, m: &Manifest) {
        let r = manifest::save(&w.store, m);
        self.done(r.map(|_| None));
    }

    /// After a change: the rows again, or what went wrong.
    fn done(&mut self, r: anyhow::Result<Option<String>>) {
        match r {
            Ok(Some(msg)) => self.m.say(Level::Ok, msg),
            Ok(None) => {}
            Err(e) => self.m.say(Level::Err, format!("{e:#}")),
        }
        self.project_refresh();
    }

    /// `a`, `e`, `d`, `g` on the Project tab.
    fn project_key(&mut self, a: &str) {
        let Some(w) = self.ws() else { return };
        let nav = self.m.project.nav_id().to_string();
        let row = self.m.project.row().cloned();
        let rid = row.as_ref().map(|r| r.id.clone()).unwrap_or_default();
        let (head, rest) = rid.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((rid.clone(), String::new()));
        match (nav.as_str(), a) {
            ("manifest", "add") => self.sheet_ask(self.t.text("project.ask_folder"), "", Ask::ProjectAdd),
            ("manifest", "delete") if head == "project" => {
                let mut m = manifest::load(&w.store);
                if let Ok(i) = rest.parse::<usize>()
                    && i < m.projects.len()
                {
                    m.projects.remove(i);
                    self.proj.scope = None;
                    self.save_manifest(&w, &m);
                }
            }
            ("manifest", "make") => {
                let root = w.root.clone();
                self.m.say(Level::Info, self.t.text("notice.reading"));
                self.background(
                    move || {
                        let m = manifest::load(&w.store);
                        let taken: Vec<String> = m.projects.iter().flat_map(|p| p.paths.clone()).collect();
                        (w, manifest::scan::detect(&root, |p| taken.iter().any(|t| t == p)))
                    },
                    |app, (w, found)| {
                        let mut m = manifest::load(&w.store);
                        if m.presets.is_empty() && !found.root.is_empty() {
                            m.set_presets(None, &found.root);
                        }
                        let n = found.projects.len();
                        for s in found.projects {
                            let ids: Vec<String> = m.projects.iter().map(|p| p.id.clone()).collect();
                            m.projects.push(manifest::Project::new(&s.name, &s.path, s.presets.clone(), &ids));
                            let last = m.projects.len() - 1;
                            m.set_presets(Some(last), &s.presets);
                        }
                        let r = manifest::save(&w.store, &m).map(|_| Some(app.text_n("project.detected", &[("n", n.to_string())])));
                        app.done(r);
                    },
                );
            }
            ("intent", "make") => {
                if !pipeline::interview(&w.store).questions.is_empty() {
                    self.write_intent();
                } else {
                    self.sheet_ask(self.t.text("project.ask_idea"), "", Ask::Idea);
                }
            }
            ("intent", "edit") => self.open_in_editor(&w.store.path("intent.md"), None),
            ("requirements", "make") => {
                let intent = pipeline::intent(&w.store);
                if intent.trim().is_empty() {
                    return self.m.say(Level::Warn, self.t.text("project.intent_first"));
                }
                self.agent_job("project.writing_reqs", move |w, s| {
                    let m = manifest::load(&w.store);
                    let rules = if m.in_use() { m.to_markdown() } else { String::new() };
                    let prompt = pipeline::requirements_prompt(&intent, &pipeline::platform_section(&w.store), &rules, &pipeline::requirements(&w.store));
                    let reply = cosmo_core::providers::complete(&s, "default", &prompt, &w.root)?;
                    let n = pipeline::apply_requirements(&w.store, &reply)?;
                    Ok(format!("{n}"))
                }, "project.reqs_done");
            }
            ("requirements", "add") => self.sheet_ask(self.t.text("project.ask_req"), "", Ask::ReqAdd),
            ("requirements", "edit") if head == "req" => {
                let text = pipeline::requirements(&w.store).into_iter().find(|r| r.id == rest).map(|r| r.text).unwrap_or_default();
                self.sheet_ask(self.t.text("project.ask_req"), &text, Ask::ReqEdit(rest));
            }
            ("requirements", "delete") if head == "req" => {
                let r = pipeline::update_requirements(&w.store, |reqs| reqs.retain(|r| r.id != rest));
                self.done(r.map(|_| None));
            }
            ("tasks", "make") => {
                if pipeline::requirements(&w.store).is_empty() {
                    return self.m.say(Level::Warn, self.t.text("project.reqs_first"));
                }
                let worktree = self.live.as_ref().is_some_and(|l| l.worktrees);
                self.agent_job("project.writing_tasks", move |w, s| {
                    let design = design_summary(&w.store);
                    let prompt = pipeline::tasks_prompt(&pipeline::intent(&w.store), &pipeline::platform_section(&w.store), &pipeline::requirements(&w.store), &cosmo_core::tasks::load(&w.store), &design);
                    let reply = cosmo_core::providers::complete(&s, "default", &prompt, &w.root)?;
                    let m = pipeline::apply_tasks(&w.store, &reply, worktree)?;
                    Ok(format!("{}", m.added))
                }, "project.tasks_done");
            }
            ("tasks", "delete") if head == "task" => {
                let r = cosmo_core::tasks::remove(&w.store, &rest);
                self.done(r.map(|_| None));
            }
            ("contracts", "edit") if head == "file" => self.open_in_editor(&w.root.join(&rest), None),
            ("memory" | "notes", "add") => self.sheet_ask(self.t.text("project.ask_note"), "", Ask::NoteNew { memory: nav == "memory" }),
            ("memory" | "notes", "edit") if head == "note" => {
                let dir = if nav == "memory" { w.store.memory_dir() } else { w.store.notes_dir() };
                self.open_in_editor(&dir.join(&rest), None);
            }
            ("memory" | "notes", "delete") if head == "note" => {
                let dir = if nav == "memory" { w.store.memory_dir() } else { w.store.notes_dir() };
                let r = cosmo_core::memory::trash_in(&dir, &rest);
                self.done(r.map(|_| Some(self.t.text("project.note_deleted"))));
            }
            ("skills", "make") => self.act("skills-install"),
            (nav, "make") if step_of(nav).is_some() => {
                let Some(s) = step_of(nav) else { return };
                let st = pipeline::state(&w.store);
                if !st.step(s).enabled {
                    return self.m.say(Level::Warn, self.t.text("project.step_off_first"));
                }
                let picks = st.picks(s, pipeline::project_type(&w.store, &w.root));
                let jobs = pipeline::step_jobs(s, &picks, false);
                if jobs.is_empty() {
                    return self.m.say(Level::Warn, self.t.text("project.nothing_picked"));
                }
                self.run_jobs(jobs.into(), s, 0, vec![]);
            }
            (nav, "edit") if step_of(nav).is_some() && head == "opt" => match pipeline::option_output(&w.store, &rest) {
                Some(pipeline::Output::File(p)) => self.open_in_editor(&p, None),
                Some(pipeline::Output::Diagram(key)) => {
                    if let Some(l) = self.live.as_ref()
                        && let Some(i) = l.diagram_keys.iter().position(|k| *k == key)
                    {
                        self.m.sel_diagram = i;
                    }
                    self.m.set_tab(Tab::Diagrams);
                }
                None => self.m.say(Level::Info, self.t.text("project.not_made")),
            },
            _ => {}
        }
    }

    /// The agent's work for the Plan, off the UI thread: `work` gets the
    /// workspace and the default agent's settings; its text fills `done`'s `{n}`.
    fn agent_job(&mut self, busy: &str, work: impl FnOnce(Workspace, cosmo_core::config::ProviderSettings) -> anyhow::Result<String> + Send + 'static, done: &'static str) {
        let Some((w, s)) = self.agent_ready() else { return };
        if self.proj.busy {
            return self.m.say(Level::Info, self.t.text("project.busy"));
        }
        self.proj.busy = true;
        self.m.project.busy = Some(self.text_n(busy, &[("agent", self.agent_name())]));
        self.background(
            move || work(w, s),
            move |app, r| {
                app.proj.busy = false;
                app.m.project.busy = None;
                let r = r.map(|n| Some(app.text_n(done, &[("n", n)])));
                app.done(r);
            },
        );
    }

    /// The workspace and the default agent's settings, when one was picked
    /// (else Settings opens at the agents, to pick one).
    pub(super) fn agent_ready(&mut self) -> Option<(Workspace, cosmo_core::config::ProviderSettings)> {
        let l = self.live.as_ref()?;
        match l.e.config.oneshot() {
            Ok(s) => Some((l.e.ws.clone(), s)),
            Err(_) => {
                self.m.say(Level::Warn, self.t.text("project.pick_agent"));
                self.open_settings(Some("agents"));
                None
            }
        }
    }

    fn write_intent(&mut self) {
        self.agent_job("project.writing_intent", |w, s| {
            let i = pipeline::interview(&w.store);
            let reply = cosmo_core::providers::complete(&s, "default", &pipeline::intent_prompt(&i, &pipeline::platform_section(&w.store)), &w.root)?;
            pipeline::save_intent(&w.store, pipeline::clean_text(&reply).trim())?;
            pipeline::clear_interview(&w.store)?;
            Ok(String::new())
        }, "project.intent_done");
    }

    /// A design step's jobs, one after another (a job may add more).
    fn run_jobs(&mut self, mut queue: VecDeque<Job>, step: Step, made: usize, mut errors: Vec<String>) {
        let Some(job) = queue.pop_front() else {
            self.proj.busy = false;
            self.m.project.busy = None;
            let Some(w) = self.ws() else { return };
            if made > 0 {
                _ = pipeline::mark_ran(&w.store, step);
            }
            let r = match errors.first() {
                Some(e) if made == 0 => Err(anyhow::anyhow!(e.clone())),
                Some(e) => Ok(Some(self.text_n("project.made_some", &[("n", made.to_string()), ("error", e.clone())]))),
                None => Ok(Some(self.text_n("project.made_n", &[("n", made.to_string())]))),
            };
            return self.done(r);
        };
        let Some((w, s)) = self.agent_ready() else { return };
        if made == 0 && errors.is_empty() && self.proj.busy {
            return self.m.say(Level::Info, self.t.text("project.busy"));
        }
        self.proj.busy = true;
        self.m.project.busy = Some(self.text_n("project.making", &[("what", job.title.clone()), ("agent", self.agent_name())]));
        self.background(
            move || pipeline::run_job(&w.store, &w.root, &s, &job).map_err(|e| format!("{}: {e:#}", job.title)),
            move |app, r| {
                let mut made = made;
                match r {
                    Ok(ran) => {
                        made += 1;
                        queue.extend(ran.more);
                        for warn in ran.warnings {
                            app.m.say(Level::Warn, warn);
                        }
                    }
                    Err(e) => errors.push(e),
                }
                app.run_jobs(queue, step, made, errors);
            },
        );
    }

    /// What the command line answered for a sheet.
    pub(super) fn sheet_line(&mut self, ask: Ask, line: &str) {
        let line = line.trim().to_string();
        if let Ask::Setting(what) = &ask {
            return self.setting_typed(what, &line);
        }
        let Some(w) = self.ws() else { return };
        match ask {
            Ask::Setting(_) => {}
            _ if line.is_empty() => {}
            Ask::ReqAdd => {
                let r = pipeline::update_requirements(&w.store, |reqs| {
                    let id = pipeline::next_req_id(reqs);
                    reqs.push(Requirement { id: id.clone(), text: line.clone(), ..Default::default() });
                    id
                });
                self.done(r.map(Some));
            }
            Ask::ReqEdit(id) => {
                let r = pipeline::update_requirements(&w.store, |reqs| {
                    if let Some(r) = reqs.iter_mut().find(|r| r.id == id) {
                        r.text = line.clone();
                    }
                });
                self.done(r.map(|_| None));
            }
            Ask::NoteNew { memory } => {
                let dir = if memory { w.store.memory_dir() } else { w.store.notes_dir() };
                match cosmo_core::memory::save_in(&dir, &line, &format!("# {line}\n\n"), None) {
                    Ok(name) => {
                        self.project_refresh();
                        self.open_in_editor(&dir.join(name), None);
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            Ask::ProjectAdd => {
                let path = line.trim_matches(['/', '\\']).replace('\\', "/");
                if !w.root.join(&path).is_dir() {
                    return self.m.say(Level::Warn, self.text_n("project.no_folder", &[("folder", path)]));
                }
                let mut m = manifest::load(&w.store);
                let name = path.rsplit('/').next().unwrap_or(&path).to_string();
                let ids: Vec<String> = m.projects.iter().map(|p| p.id.clone()).collect();
                m.projects.push(manifest::Project::new(&name, &path, vec![], &ids));
                self.proj.scope = Some(m.projects.len() - 1);
                self.save_manifest(&w, &m);
            }
            Ask::Idea => {
                self.agent_job("project.asking", move |w, s| {
                    let reply = cosmo_core::providers::complete(&s, "default", &pipeline::interview_prompt(&line, &pipeline::platform_section(&w.store)), &w.root)?;
                    let questions = pipeline::parse_questions(&reply)?;
                    let n = questions.len();
                    pipeline::save_interview(&w.store, &pipeline::Interview { idea: line, questions })?;
                    Ok(n.to_string())
                }, "project.asked");
            }
            Ask::Answer(n) => {
                let mut i = pipeline::interview(&w.store);
                if let Some(q) = i.questions.get_mut(n) {
                    q.answer = line;
                }
                let r = pipeline::save_interview(&w.store, &i);
                self.done(r.map(|_| None));
                // On to the next question.
                self.m.project.step(1);
            }
        }
    }

    // ---- Settings --------------------------------------------------------------------

    /// Settings, open at `at` (an entry of its list).
    pub(super) fn open_settings(&mut self, at: Option<&str>) {
        let nav: Vec<NavRow> = SETTINGS.iter().map(|(id, icon)| NavRow { id: id.to_string(), label: self.t.text(&format!("settings.{id}")), depth: 0, icon, count: String::new() }).collect();
        let nav_sel = at.and_then(|a| SETTINGS.iter().position(|(id, _)| *id == a)).unwrap_or(0);
        self.m.settings = Some(Sheet { title: self.t.text("settings.title"), nav, nav_sel, ..Default::default() });
        self.settings_refresh();
        if at.is_some()
            && let Some(s) = self.m.settings.as_mut()
        {
            s.enter_rows();
        }
    }

    pub(super) fn settings_refresh(&mut self) {
        let (rows, keys) = self.settings_rows();
        if let Some(s) = self.m.settings.as_mut() {
            s.set_rows(rows);
            s.keys = keys;
        }
    }

    fn cfg(&self) -> Config {
        self.cfg.clone().unwrap_or_else(|| Config::load().0)
    }

    fn settings_rows(&self) -> (Vec<Row>, Vec<(&'static str, String)>) {
        let t = &self.t;
        let Some(sh) = &self.m.settings else { return (vec![], vec![]) };
        let cfg = self.cfg();
        let app = self.live.as_ref().map(|l| l.e.config.clone()).unwrap_or_else(AppConfig::load);
        let on_off = |b: bool| b;
        let k = |a: &'static str, key: &str| (a, t.text(key));
        let mut rows = vec![];
        let mut keys = vec![k("pick", "settings.key_change"), k("back", "settings.key_back")];
        match sh.nav_id() {
            "appearance" => {
                rows.push(Row::choice("theme", t.text("settings.theme"), t.name.clone(), t.text("settings.theme_about")));
                let layout = match &cfg.layout {
                    Some(l) => l.clone(),
                    None => self.text_n("settings.layout_theme", &[("layout", t.layout.clone())]),
                };
                rows.push(Row::choice("layout", t.text("settings.layout"), layout, t.text("settings.layout_about")));
                rows.push(Row::toggle("animations", t.text("settings.animations"), on_off(cfg.animations), t.text("settings.animations_about")));
                rows.push(Row::choice("fps", t.text("settings.fps"), cfg.fps.to_string(), t.text("settings.fps_about")));
                rows.push(Row::toggle("art", t.text("settings.art"), cfg.art, t.text("settings.art_about")));
                rows.push(Row::toggle("mouse", t.text("settings.mouse"), cfg.mouse, t.text("settings.mouse_about")));
                rows.push(Row::choice("cursor", t.text("settings.cursor"), cfg.cursor.clone(), t.text("settings.cursor_about")));
                rows.push(Row::toggle("live_reload", t.text("settings.live_reload"), cfg.live_reload, t.text("settings.live_reload_about")));
            }
            "agents" => {
                rows.push(Row::text(t.text("settings.shared")).tone("dim"));
                let agent = match (&cfg.agent, app.default_agent_chosen) {
                    (Some(a), _) => a.clone(),
                    (None, true) => app.default_agent.label().to_string(),
                    (None, false) => t.text("settings.not_chosen"),
                };
                rows.push(Row::choice("default_agent", t.text("settings.default_agent"), agent, t.text("settings.default_agent_about")));
                rows.push(Row::toggle("worktrees", t.text("settings.worktrees"), cfg.worktrees, t.text("settings.worktrees_about")));
                rows.push(Row::toggle("trust_workspaces", t.text("settings.trust"), app.trust_workspaces, t.text("settings.trust_about")));
                let hold = if app.permission_hold_secs == 0 { t.text("settings.never") } else { format!("{} s", app.permission_hold_secs) };
                rows.push(Row::choice("permission_hold_secs", t.text("settings.hold"), hold, t.text("settings.hold_about")));
                rows.push(Row::toggle("coordinators_approve", t.text("settings.coordinators"), app.coordinators_approve, t.text("settings.coordinators_about")));
                let hib = if app.hibernate_after_mins == 0 { t.text("settings.never") } else { format!("{} min", app.hibernate_after_mins) };
                rows.push(Row::choice("hibernate_after_mins", t.text("settings.hibernate"), hib, t.text("settings.hibernate_about")));
                rows.push(Row::toggle("auto_continue_after_limit", t.text("settings.auto_continue"), app.auto_continue_after_limit, t.text("settings.auto_continue_about")));
                rows.push(Row::toggle("cosmo_mcp_server", t.text("settings.mcp"), app.cosmo_mcp_server, t.text("settings.mcp_about")));
            }
            "background" => {
                rows.push(Row::text(t.text("settings.shared")).tone("dim"));
                rows.push(Row::toggle("keep_running_in_background", t.text("settings.keep_running"), app.keep_running_in_background, t.text("settings.keep_running_about")));
                rows.push(Row::toggle("resume_agents_on_restore", t.text("settings.resume"), app.resume_agents_on_restore, t.text("settings.resume_about")));
                rows.push(Row::toggle("terminal_history", t.text("settings.history"), app.terminal_history, t.text("settings.history_about")));
            }
            "editor" => {
                rows.push(Row::input("editor", t.text("settings.editor"), cfg.editor.clone(), t.text("settings.editor_about")));
                rows.push(Row::toggle("normal_mode_tabs", t.text("settings.normal_mode_tabs"), cfg.normal_mode_tabs, t.text("settings.normal_mode_tabs_about")));
                rows.push(Row::input("prefix", t.text("settings.prefix"), self.m.keymap.prefix.label(), t.text("settings.prefix_about")));
            }
            "keys" => {
                rows.push(Row::text(t.text("settings.keys_about")).tone("dim"));
                let mut section = None;
                for (sec, action, _, about) in crate::core::keymap::ACTIONS {
                    if section != Some(*sec) {
                        section = Some(*sec);
                        rows.push(Row::heading(t.text(&format!("settings.keys_{}", if sec.is_empty() { "main" } else { sec })))) ;
                    }
                    let full = if sec.is_empty() { action.to_string() } else { format!("{sec}.{action}") };
                    rows.push(Row::input(&format!("key:{full}"), action.replace('_', " "), self.m.keymap.labels(&full).join("  "), about.to_string()));
                }
                keys = vec![k("pick", "settings.key_rebind"), k("back", "settings.key_back")];
            }
            "crews" => {
                self.crew_rows(&mut rows);
                keys = vec![k("pick", "settings.key_change"), k("back", "settings.key_back")];
            }
            "connections" => {
                for (cmd, key) in [("accounts", "settings.c_accounts"), ("mcp", "settings.c_mcp"), ("skills", "settings.c_skills"), ("plugins", "settings.c_plugins"), ("sources", "settings.c_sources"), ("machines", "settings.c_machines"), ("automations", "settings.c_automations"), ("doctor", "settings.c_doctor")] {
                    let about = crate::core::commands::lookup(cmd).map(|s| s.summary.to_string()).unwrap_or_default();
                    rows.push(Row::button(&format!("cmd:{cmd}"), t.text(key), about));
                }
                keys = vec![k("pick", "settings.key_open"), k("back", "settings.key_back")];
            }
            "files" => {
                rows.push(Row::text(t.text("settings.files_about")).tone("dim"));
                let tui = crate::paths::config_file();
                let cosmo = AppConfig::dir().join("config.json");
                rows.push(Row::button("file:tui", t.text("settings.file_tui"), crate::theme::user::pretty(&tui)));
                rows.push(Row::button("file:cosmo", t.text("settings.file_cosmo"), crate::theme::user::pretty(&cosmo)));
                keys = vec![k("pick", "settings.key_open"), k("back", "settings.key_back")];
            }
            _ => {}
        }
        (rows, keys)
    }

    fn settings_pick(&mut self) {
        let Some(sh) = self.m.settings.as_mut() else { return };
        if !sh.in_rows {
            sh.enter_rows();
            return;
        }
        let Some(row) = sh.row().cloned() else { return };
        let id = row.id.clone();
        match &row.kind {
            Kind::Toggle(on) => self.setting_bool(&id, !on),
            Kind::Choice if id == "theme" => self.m.menu = Some(Menu::themes(&self.t)),
            Kind::Choice => self.settings_change(false),
            Kind::Input => {
                let start = match id.split_once(':') {
                    Some(("key", full)) => self.m.keymap.specs(full).join(" "),
                    _ if id == "prefix" => self.m.keymap.prefix.spec(),
                    _ => row.value.clone(),
                };
                let prompt = if let Some(("key", full)) = id.split_once(':') { self.text_n("settings.ask_keys", &[("action", full.to_string())]) } else { row.label.clone() };
                self.sheet_ask(prompt, &start, Ask::Setting(id));
            }
            Kind::Button if id.starts_with("crew") => {
                self.crew_button(&id);
                self.settings_refresh();
            }
            Kind::Button => match id.split_once(':') {
                Some(("cmd", cmd)) => {
                    self.m.settings = None;
                    self.command(cmd);
                }
                Some(("file", which)) => {
                    let path = if which == "tui" { crate::paths::config_file() } else { AppConfig::dir().join("config.json") };
                    self.m.settings = None;
                    self.open_in_editor(&path, None);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn settings_key(&mut self, _a: &str) {}

    fn settings_change(&mut self, back: bool) {
        let Some(id) = self.m.settings.as_ref().map(|s| s.row_id().to_string()) else { return };
        if id.starts_with("crew") {
            self.crew_change(&id, back);
            return self.settings_refresh();
        }
        let cfg = self.cfg();
        match id.as_str() {
            "theme" => {
                let all: Vec<String> = crate::theme::available().into_iter().map(|(id, _)| id).collect();
                let next = cycle(&all, &self.t.id, back);
                if self.use_theme(&next) {
                    self.save_setting(&["theme"], Some(toml_edit::value(next.clone())), |c| c.theme = next);
                }
            }
            "layout" => {
                // The theme's own layout is the first choice, so it is not offered twice.
                let own = self.t.layout.clone();
                let mut all: Vec<Option<String>> = vec![None];
                all.extend(ui_layouts().into_iter().filter(|n| *n != own).map(Some));
                let next = cycle(&all, &cfg.layout, back);
                self.layout = next.clone();
                self.load_layout();
                self.stamp = self.files();
                let item = next.clone().map(toml_edit::value);
                self.save_setting(&["layout"], item, |c| c.layout = next);
            }
            "cursor" => {
                let values: Vec<String> = crate::ui::cursor::VALUES.iter().map(|v| v.to_string()).collect();
                let next = cycle(&values, &cfg.cursor, back);
                self.save_setting(&["cursor"], Some(toml_edit::value(next.clone())), |c| c.cursor = next);
            }
            "fps" => {
                let next = cycle(FPS, &cfg.fps, back);
                self.save_setting(&["fps"], Some(toml_edit::value(next as i64)), |c| c.fps = next);
            }
            "default_agent" => {
                let Some(l) = self.live.as_ref() else { return };
                let agents = l.e.agents();
                let kinds: Vec<_> = agents.iter().map(|a| a.kind).collect();
                if kinds.is_empty() {
                    return;
                }
                let cur = l.e.config.default_agent;
                // Not chosen yet: the first change takes the one shown.
                let next = if l.e.config.default_agent_chosen || !kinds.contains(&cur) { cycle(&kinds, &cur, back) } else { cur };
                self.save_cosmo(|c| {
                    c.default_agent = next;
                    c.default_agent_chosen = true;
                });
                // This TUI's own choice gives way to the shared one.
                if cfg.agent.is_some() {
                    self.save_setting(&["agent"], None, |c| c.agent = None);
                }
                if let Some(l) = self.live.as_mut() {
                    l.agent = Some(next.id().to_string());
                }
            }
            "permission_hold_secs" => {
                let cur = self.live.as_ref().map(|l| l.e.config.permission_hold_secs).unwrap_or(0);
                let next = cycle(HOLD_SECS, &cur, back);
                self.save_cosmo(|c| c.permission_hold_secs = next);
            }
            "hibernate_after_mins" => {
                let cur = self.live.as_ref().map(|l| l.e.config.hibernate_after_mins).unwrap_or(0);
                let next = cycle(HIBERNATE_MINS, &cur, back);
                self.save_cosmo(|c| c.hibernate_after_mins = next);
            }
            _ => {
                // A switch: left and right flip it too.
                if let Some(Kind::Toggle(on)) = self.m.settings.as_ref().and_then(|s| s.row()).map(|r| r.kind.clone()) {
                    self.setting_bool(&id, !on);
                }
            }
        }
        self.settings_refresh();
    }

    fn setting_bool(&mut self, id: &str, on: bool) {
        let v = || Some(toml_edit::value(on));
        match id {
            "animations" => self.save_setting(&["animations"], v(), |c| c.animations = on),
            "art" => {
                self.save_setting(&["art"], v(), |c| c.art = on);
                // The theme again, with its art or without.
                let id = self.t.id.clone();
                self.use_theme(&id);
            }
            "mouse" => {
                self.save_setting(&["mouse"], v(), |c| c.mouse = on);
                let mut out = std::io::stdout();
                _ = if on { ratatui::crossterm::execute!(out, ratatui::crossterm::event::EnableMouseCapture) } else { ratatui::crossterm::execute!(out, ratatui::crossterm::event::DisableMouseCapture) };
            }
            "live_reload" => self.save_setting(&["live_reload"], v(), |c| c.live_reload = on),
            "normal_mode_tabs" => self.save_setting(&["normal_mode_tabs"], v(), |c| c.normal_mode_tabs = on),
            "worktrees" => {
                self.save_setting(&["worktrees"], v(), |c| c.worktrees = on);
                self.save_cosmo(|c| c.worktree_by_default = on);
                if let Some(l) = self.live.as_mut() {
                    l.worktrees = on;
                }
            }
            "trust_workspaces" => self.save_cosmo(|c| c.trust_workspaces = on),
            "coordinators_approve" => self.save_cosmo(|c| c.coordinators_approve = on),
            "auto_continue_after_limit" => self.save_cosmo(|c| c.auto_continue_after_limit = on),
            "cosmo_mcp_server" => self.save_cosmo(|c| c.cosmo_mcp_server = on),
            "keep_running_in_background" => self.save_cosmo(|c| c.keep_running_in_background = on),
            "resume_agents_on_restore" => self.save_cosmo(|c| c.resume_agents_on_restore = on),
            "terminal_history" => self.save_cosmo(|c| c.terminal_history = on),
            _ => return,
        }
        self.settings_refresh();
    }

    /// A setting of this TUI: into `config.toml`, and in use now.
    fn save_setting(&mut self, at: &[&str], value: Option<toml_edit::Item>, apply: impl FnOnce(&mut Config)) {
        let mut cfg = self.cfg();
        apply(&mut cfg);
        cfg.fps = cfg.fps.clamp(1, 60);
        self.cfg = Some(cfg);
        // The preview tries things; it keeps nothing.
        if self.live.is_some()
            && let Err(e) = Config::write(at, value)
        {
            self.m.say(Level::Err, format!("{e:#}"));
        }
    }

    /// A setting of Cosmo's own (shared with the desktop app): into
    /// `config.json`, read fresh first so the app's changes stay.
    fn save_cosmo(&mut self, apply: impl Fn(&mut AppConfig)) {
        if self.live.is_none() {
            return self.m.say(Level::Info, self.t.text("settings.preview"));
        }
        let mut c = AppConfig::load();
        apply(&mut c);
        if let Err(e) = c.save() {
            return self.m.say(Level::Err, format!("{e:#}"));
        }
        if let Some(l) = self.live.as_mut() {
            l.config_saved();
            apply(&mut l.e.config);
            l.e.orch.set_config(l.e.config.clone());
        }
    }

    /// A setting typed on the command line.
    fn setting_typed(&mut self, id: &str, line: &str) {
        if self.crew_typed(id, line) {
            return;
        }
        match id.split_once(':') {
            Some(("key", full)) => {
                let keys: Vec<String> = line.split_whitespace().map(str::to_string).collect();
                for k in &keys {
                    if let Err(e) = crate::core::keymap::Key::parse(k) {
                        return self.m.say(Level::Err, e);
                    }
                }
                let at: Vec<&str> = std::iter::once("keys").chain(full.split('.')).collect();
                let arr = toml_edit::Array::from_iter(keys.iter().map(String::as_str));
                let value = toml_edit::value(arr);
                let (sec, action) = full.split_once('.').unwrap_or(("", full));
                self.save_setting(&at, Some(value), |c| {
                    let list = toml::Value::Array(keys.iter().map(|k| toml::Value::String(k.clone())).collect());
                    if sec.is_empty() {
                        c.keys.insert(action.to_string(), list);
                    } else {
                        let t = c.keys.entry(sec.to_string()).or_insert_with(|| toml::Value::Table(Default::default()));
                        if let Some(t) = t.as_table_mut() {
                            t.insert(action.to_string(), list);
                        }
                    }
                });
                self.rekey();
            }
            _ if id == "prefix" => {
                if let Err(e) = crate::core::keymap::Key::parse(line) {
                    return self.m.say(Level::Err, e);
                }
                let l = line.to_string();
                self.save_setting(&["prefix"], Some(toml_edit::value(l.clone())), |c| c.prefix = l);
                self.rekey();
            }
            _ if id == "editor" && !line.is_empty() => {
                let l = line.to_string();
                self.save_setting(&["editor"], Some(toml_edit::value(l.clone())), |c| c.editor = l);
                self.m.say(Level::Info, self.t.text("settings.next_start"));
            }
            _ => {}
        }
        self.settings_refresh();
    }

    /// The layout picked (`:layout`), kept for the next start.
    pub(super) fn keep_layout(&mut self, l: String) {
        self.save_setting(&["layout"], Some(toml_edit::value(l.clone())), |c| c.layout = Some(l));
    }

    /// The theme in use, kept for the next start (not in a preview).
    pub(super) fn keep_theme(&mut self) {
        if self.live.is_none() {
            return;
        }
        let id = self.t.id.clone();
        self.save_setting(&["theme"], Some(toml_edit::value(id.clone())), |c| c.theme = id);
        if self.m.settings.is_some() {
            self.settings_refresh();
        }
    }

    /// The keys again, from the settings.
    fn rekey(&mut self) {
        let (km, warn) = self.cfg().keymap();
        if let Some(w) = warn.first() {
            self.m.say(Level::Warn, format!("config.toml: {w}"));
        }
        self.m.keymap = km;
        let tab = self.m.tab;
        self.m.set_tab(tab);
    }
}

/// Every layout there is (built in and yours).
fn ui_layouts() -> Vec<String> {
    crate::ui::tree::available().into_iter().map(|(n, _)| n).collect()
}

/// What design exists, for the tasks prompt (as the desktop app writes it).
fn design_summary(store: &cosmo_core::store::Store) -> String {
    let st = pipeline::state(store);
    let lines: Vec<String> = st.enabled().into_iter().filter(|s| st.step(*s).ran_at > 0).map(|s| format!("- {}", tr(s.key()))).collect();
    let design = if lines.is_empty() {
        String::new()
    } else {
        format!(
            "\n## Design that exists\nRead it before planning (diagrams in .cosmo/diagrams and diagrams/, contracts in contracts/, screens in .cosmo/ui, documents in docs/):\n{}\n",
            lines.join("\n")
        )
    };
    design + &cosmo_core::screens::tasks_note(store)
}

