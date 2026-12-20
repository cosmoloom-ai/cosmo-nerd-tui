//! The rest of the desktop app: plain terminals, scheduled automations,
//! MCP servers, skills, plugins, Linear and Jira, saved machines, agent
//! accounts, and opening another folder as the workspace.

use super::{App, Confirm};
use crate::core::commands::Command as C;
use crate::live::{Live, Login};
use crate::ui::model::{Level, Menu, MenuItem, Run, Tab};
use cosmo_core::accounts::{self, Provider};
use cosmo_core::automations::{self, Draft, schedule};
use cosmo_core::integrations::{self as integ, Auth, Connection, Credential, Integrations, Keychain, Ureq, jira, linear};
use cosmo_core::mcp::{self, McpStore};
use cosmo_core::remote::{self, MachineStore};
use cosmo_core::skill_places;
use cosmo_core::user_plugins::{Home, Prepared};
use ratatui::style::Style;
use ratatui::text::Line;
use std::path::{Path, PathBuf};

/// How many issues a list asks for.
const PAGE: usize = 50;

/// What the lists last shown were, and work waiting on an answer.
#[derive(Default)]
pub struct Extra {
    linear: Vec<linear::Issue>,
    jira: Vec<(jira::Issue, String)>,
    recent: Vec<PathBuf>,
    /// A plugin read and checked, waiting for the yes to install.
    plugin: Option<Prepared>,
}

/// What the command line asks for (a token, a folder on a machine).
#[derive(Clone, Debug)]
pub enum Ask {
    /// Linear's API key, or Jira's token (with the site and the email).
    Token { provider: integ::Provider, site: String, email: String },
    /// A folder on a saved machine.
    RemoteFolder(String),
}

fn fill(t: &crate::theme::Theme, key: &str, vars: &[(&str, String)]) -> String {
    t.text_with(key, &|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()))
}

fn when(unix: i64) -> String {
    schedule::local_time(unix)
}

/// `~/x`, or a folder relative to `base`, without `..` and `.` in it.
fn folder(typed: &str, base: &Path) -> PathBuf {
    let typed = typed.trim();
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let path = match (typed.strip_prefix("~"), home) {
        (Some(rest), Some(h)) => h.join(rest.trim_start_matches(['/', '\\'])),
        _ if Path::new(typed).is_absolute() => PathBuf::from(typed),
        _ => base.join(typed),
    };
    let mut clean = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => _ = clean.pop(),
            std::path::Component::CurDir => {}
            other => clean.push(other),
        }
    }
    clean
}

/// `daily 09:00 do this`, `weekly mon 9:30 …`, `hourly :15 …`, `"0 9 * * 1-5" …`:
/// the schedule (an RRULE or cron) and the prompt.
pub fn parse_schedule(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('"') {
        let (expr, prompt) = rest.split_once('"')?;
        schedule::parse(expr.trim()).ok()?;
        return Some((expr.trim().to_string(), prompt.trim().to_string()));
    }
    let mut words = text.split_whitespace().peekable();
    let preset = schedule::Preset::parse(&words.next()?.to_lowercase())?;
    let (mut hour, mut minute, mut day) = (9u8, 0u8, 1u8);
    while let Some(w) = words.peek() {
        if let Some(m) = w.strip_prefix(':').and_then(|m| m.parse::<u8>().ok()).filter(|m| *m < 60) {
            minute = m;
        } else if let Some((h, m)) = schedule::parse_time(w) {
            (hour, minute) = (h, m);
        } else if let Some(d) = schedule::parse_day(w) {
            day = d;
        } else {
            break;
        }
        words.next();
    }
    let prompt = words.collect::<Vec<_>>().join(" ");
    Some((schedule::build_rrule(preset, hour, minute, day), prompt))
}

impl App {
    /// The commands of this module; the rest go back.
    pub(super) fn extra(&mut self, cmd: C) -> Option<C> {
        let needs_workspace = matches!(cmd, C::Shell | C::Automations | C::Automate(_) | C::Mcp(_) | C::Sources(_) | C::Accounts | C::Cd(_) | C::Workspaces | C::Machines(_));
        if self.live.is_none() && needs_workspace {
            self.m.say(Level::Info, self.t.text("notice.preview_only"));
            return None;
        }
        let t = self.t.clone();
        match cmd {
            C::Shell => {
                let l = self.live.as_mut()?;
                let cwd = l.picked_worktree(&self.m).unwrap_or_else(|| l.e.root().to_path_buf());
                match l.open_shell(&cwd) {
                    Ok(_) => self.m.set_tab(Tab::Sessions),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            C::Automations => self.automations_menu(),
            C::Automate(text) => self.automate(&text),
            C::Mcp(arg) => match arg.strip_prefix("add").map(str::trim) {
                Some(line) if !line.is_empty() => self.mcp_add(line),
                Some(_) => {
                    self.m.cmdline = Some("mcp add ".into());
                }
                None => self.mcp_menu(),
            },
            C::Skills => self.skills_menu(),
            C::Plugins(arg) => match arg.strip_prefix("add").map(str::trim) {
                Some(spec) if !spec.is_empty() => self.plugin_prepare(spec.to_string(), None),
                Some(_) => self.m.cmdline = Some("plugins add ".into()),
                None => self.plugins_menu(),
            },
            C::Sources(words) => self.sources(words),
            C::Connect(arg) => {
                let w: Vec<&str> = arg.split_whitespace().collect();
                let ask = match w.as_slice() {
                    ["linear"] => Ask::Token { provider: integ::Provider::Linear, site: String::new(), email: String::new() },
                    ["jira", site, email] => Ask::Token { provider: integ::Provider::Jira, site: integ::normalize_url(site).unwrap_or_else(|| site.to_string()), email: email.to_string() },
                    _ => {
                        self.m.say(Level::Warn, crate::core::commands::lookup("connect").map(|s| format!(":connect {}", s.usage)).unwrap_or_default());
                        return None;
                    }
                };
                let key = if matches!(ask, Ask::Token { provider: integ::Provider::Linear, .. }) { "sources.token_linear" } else { "sources.token_jira" };
                self.ask_line(t.text(key), true, ask);
            }
            C::Disconnect(which) => {
                let Some(p) = integ::Provider::from_id(which.trim()) else {
                    self.m.say(Level::Warn, ":disconnect linear | jira");
                    return None;
                };
                let all = Integrations::load();
                let Some(c) = all.get(p).cloned() else {
                    self.m.say(Level::Info, fill(&t, "sources.not_connected", &[("provider", p.label().to_string())]));
                    return None;
                };
                match integ::disconnect(&Keychain, &c.slot()) {
                    Ok(()) => self.m.say(Level::Ok, fill(&t, "sources.disconnected", &[("provider", p.label().to_string())])),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            C::Machines(arg) => match arg.strip_prefix("add").map(str::trim) {
                Some(target) if !target.is_empty() => {
                    let store = MachineStore::user();
                    let made = match target.strip_prefix("wsl:") {
                        Some(distro) => store.add_wsl(distro, None),
                        None => {
                            let blocks = remote::ssh_config::user_config().map(|p| remote::ssh_config::parse_file(&p)).unwrap_or_default();
                            store.add_ssh(target, None, &blocks)
                        }
                    };
                    match made {
                        Ok(m) => self.m.say(Level::Ok, fill(&t, "machines.added", &[("name", m.label)])),
                        Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                    }
                }
                Some(_) => self.m.cmdline = Some("machines add ".into()),
                None => self.machines_menu(),
            },
            C::Accounts => self.accounts_menu(),
            C::Workspaces => {
                let recent: Vec<PathBuf> = cosmo_core::config::AppConfig::load().recent.into_iter().filter(|p| p.is_dir()).collect();
                if recent.is_empty() {
                    self.m.say(Level::Info, t.text("workspaces.none"));
                    return None;
                }
                let here = self.live.as_ref().map(|l| l.e.root().to_path_buf());
                let items = recent
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let mark = if here.as_deref().is_some_and(|h| crate::automate::same_folder(h, p)) { " ●" } else { "" };
                        MenuItem::new(format!("{name}{mark}"), crate::theme::user::pretty(p), None, Run::Do(format!("ws {i}")))
                    })
                    .collect();
                self.extra.recent = recent;
                self.m.menu = Some(Menu::searchable(t.text("menu.workspaces"), items, &t));
            }
            C::Cd(typed) => {
                let base = self.live.as_ref().map(|l| l.e.root().to_path_buf()).unwrap_or_default();
                let dir = folder(&typed, &base);
                if dir.is_dir() {
                    self.switch_workspace(dir);
                } else {
                    self.m.say(Level::Warn, fill(&t, "workspaces.not_a_folder", &[("folder", typed)]));
                }
            }
            other => return Some(other),
        }
        None
    }

    /// The command line asks for one line (masked when `secret`).
    fn ask_line(&mut self, prompt: String, secret: bool, ask: Ask) {
        self.m.menu = None;
        self.pending = Some(super::features::Pending::Extra(ask));
        self.m.prompt = Some(prompt);
        self.m.secret = secret;
        self.m.cmdline = Some(String::new());
    }

    /// The line typed for an [`Ask`].
    pub(super) fn answered_line(&mut self, ask: Ask, line: &str) {
        self.m.secret = false;
        let line = line.trim().to_string();
        if line.is_empty() {
            return;
        }
        match ask {
            Ask::Token { provider, site, email } => {
                let auth = if provider == integ::Provider::Jira { Auth::Basic } else { Auth::Token };
                let cred = Credential { conn: Connection { provider: Some(provider), url: site, email, auth, ..Default::default() }, secret: line };
                self.m.say(Level::Info, self.t.text("notice.working"));
                self.background(
                    move || integ::connect(&Ureq, &Keychain, &cred).map_err(|e| e.message()),
                    move |app, r| match r {
                        Ok(c) => {
                            let account = if c.account.is_empty() { c.email.clone() } else { c.account.clone() };
                            app.m.say(Level::Ok, fill(&app.t, "sources.connected", &[("provider", provider.label().to_string()), ("account", account)]));
                        }
                        Err(e) => app.m.say(Level::Err, e),
                    },
                );
            }
            Ask::RemoteFolder(id) => {
                let Some(m) = MachineStore::user().find(&id) else { return };
                self.m.say(Level::Info, fill(&self.t, "machines.opening", &[("name", m.label.clone())]));
                let path = line;
                self.background(
                    move || -> anyhow::Result<PathBuf> {
                        if m.is_wsl() {
                            let linux = if path.starts_with('~') {
                                let home = remote::wsl::home(&m.distro).ok_or_else(|| anyhow::anyhow!("no home folder in {}", m.distro))?;
                                format!("{home}{}", path.trim_start_matches('~'))
                            } else {
                                path
                            };
                            let dir = remote::wsl::unc(&m.distro, &linux);
                            anyhow::ensure!(dir.is_dir(), "{linux} is not on {}", m.label);
                            Ok(dir)
                        } else {
                            remote::stand_in(&remote::stand_in_base(), &m, &path)
                        }
                    },
                    |app, r| match r {
                        Ok(dir) => app.switch_workspace(dir),
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
        }
    }

    /// Leaves this workspace (its agents and terminals keep running in the
    /// background core) and opens `dir`.
    pub(super) fn switch_workspace(&mut self, dir: PathBuf) {
        let Some(cfg) = self.cfg.clone() else { return };
        let before = self.live.as_ref().map(|l| l.e.root().to_path_buf());
        if let Some(mut old) = self.live.take() {
            old.close(&mut self.m, false);
        }
        let m = &mut self.m;
        m.sessions.clear();
        m.selected = 0;
        m.sel_worktree = None;
        m.worktrees.clear();
        m.radar.clear();
        m.doc = None;
        m.diagrams.clear();
        m.sel_diagram = 0;
        m.screens.clear();
        m.sel_screen = 0;
        m.term_frame = None;
        m.code_frame = None;
        m.menu = None;
        match Live::open(&dir, &self.t, &cfg) {
            Ok(l) => {
                self.live = Some(l);
                self.m.set_tab(Tab::Sessions);
                self.m.say(Level::Ok, fill(&self.t, "workspaces.opened", &[("folder", crate::theme::user::pretty(&dir))]));
            }
            Err(e) => {
                self.m.say(Level::Err, format!("{}: {e:#}", dir.display()));
                if let Some(back) = before {
                    self.live = Live::open(&back, &self.t, &cfg).ok();
                }
            }
        }
    }

    // ---- automations ----------------------------------------------------------

    fn automations_menu(&mut self) {
        let t = self.t.clone();
        let Some(l) = self.live.as_ref() else { return };
        let root = l.e.root().to_path_buf();
        let book = automations::load();
        let mut items: Vec<MenuItem> = book
            .automations
            .iter()
            .map(|a| {
                let mine = crate::automate::same_folder(&a.workspace, &root);
                let state = if !a.enabled {
                    t.text("auto.paused")
                } else {
                    fill(&t, "auto.next", &[("when", when(a.next_run_at))])
                };
                let last = book.latest_run(&a.id).map(|r| format!(" · {}", r.status.key())).unwrap_or_default();
                let place = if mine { String::new() } else { format!(" · {}", t.text("auto.elsewhere")) };
                MenuItem::new(a.name.clone(), format!("{} · {state}{last}{place}", schedule::label_en(&a.schedule)), None, Run::Do(format!("auto {}", a.id)))
            })
            .collect();
        items.push(MenuItem::new(t.text("auto.new"), t.text("auto.new_about"), Some('n'), Run::Type("automate daily 09:00 ".into())));
        if items.len() == 1 {
            self.m.say(Level::Info, t.text("auto.none"));
        }
        self.m.menu = Some(Menu::searchable(t.text("menu.automations"), items, &t));
    }

    fn automate(&mut self, text: &str) {
        let t = self.t.clone();
        let Some(l) = self.live.as_mut() else { return };
        let Some((rule, prompt)) = parse_schedule(text).filter(|(_, p)| !p.is_empty()) else {
            return self.m.say(Level::Warn, t.text("auto.bad_schedule"));
        };
        let name: String = cosmo_core::session::history::one_line(&prompt, 48);
        let agent = Some(l.e.config.default_agent);
        let d = Draft { name, prompt, agent, workspace: l.e.root().to_path_buf(), schedule: rule, enabled: true, ..Default::default() };
        match automations::update(|b| b.create(&d, cosmo_core::model::now())) {
            Ok(Ok(a)) => {
                l.sched.kick = true;
                self.m.say(Level::Ok, fill(&t, "auto.added", &[("name", a.name.clone()), ("schedule", schedule::label_en(&a.schedule)), ("when", when(a.next_run_at))]));
            }
            Ok(Err(e)) | Err(e) => self.m.say(Level::Err, format!("{e:#}")),
        }
    }

    fn automation_menu(&mut self, id: &str) {
        let t = self.t.clone();
        let Some(a) = automations::load().get(id).cloned() else { return };
        let toggle = if a.enabled { t.text("auto.pause") } else { t.text("auto.resume") };
        let items = vec![
            MenuItem::new(t.text("auto.run_now"), t.text("auto.run_now_about"), Some('r'), Run::Do(format!("auto-run {id}"))),
            MenuItem::new(toggle, schedule::label_en(&a.schedule), Some('p'), Run::Do(format!("auto-toggle {id}"))),
            MenuItem::new(t.text("auto.runs"), String::new(), Some('h'), Run::Do(format!("auto-runs {id}"))),
            MenuItem { danger: true, ..MenuItem::new(t.text("auto.delete"), String::new(), Some('d'), Run::Do(format!("auto-delete {id}"))) },
        ];
        self.m.menu = Some(Menu::new(a.name, items, None));
    }

    // ---- MCP, skills, plugins ---------------------------------------------------

    fn mcp_menu(&mut self) {
        let t = self.t.clone();
        let Some(l) = self.live.as_ref() else { return };
        let key = mcp::workspace_key(l.e.root());
        let mut items: Vec<MenuItem> = McpStore::user()
            .list()
            .iter()
            .map(|s| {
                let here = if s.workspaces.is_on(Some(&key)) { t.text("mcp.on_here") } else { t.text("mcp.off_here") };
                MenuItem::new(s.name.clone(), format!("{here} · {}", s.detail()), None, Run::Do(format!("mcp {}", s.id)))
            })
            .collect();
        items.push(MenuItem::new(t.text("mcp.add"), t.text("mcp.add_about"), Some('a'), Run::Type("mcp add ".into())));
        self.m.menu = Some(Menu::searchable(t.text("menu.mcp"), items, &t));
    }

    fn mcp_add(&mut self, line: &str) {
        let t = self.t.clone();
        let drafts = match mcp::paste::parse(line) {
            Ok(d) if !d.is_empty() => d,
            Ok(_) => return self.m.say(Level::Warn, t.text("mcp.none")),
            Err(e) => return self.m.say(Level::Err, format!("{e:#}")),
        };
        let store = McpStore::user();
        for d in drafts {
            match store.add(&d) {
                Ok(s) => self.m.say(Level::Ok, fill(&t, "mcp.added", &[("name", s.name)])),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            }
        }
    }

    fn skills_menu(&mut self) {
        let t = self.t.clone();
        let installed = skill_places::global_installed();
        let mut items = vec![];
        if installed {
            items.push(MenuItem::new(t.text("skills.update"), t.text("skills.about"), Some('u'), Run::Do("skills-install".into())));
            items.push(MenuItem { danger: true, ..MenuItem::new(t.text("skills.uninstall"), String::new(), Some('x'), Run::Do("skills-uninstall".into())) });
        } else {
            items.push(MenuItem::new(t.text("skills.install"), t.text("skills.about"), Some('i'), Run::Do("skills-install".into())));
        }
        let mut all = cosmo_core::skills::built_in();
        if let Some(l) = self.live.as_ref() {
            all.extend(cosmo_core::skills::workspace(&l.e.ws.store));
        }
        all.extend(Home::user().skills());
        for s in &all {
            let from = match &s.source {
                cosmo_core::skills::SkillSource::BuiltIn => t.text("skills.built_in"),
                cosmo_core::skills::SkillSource::Workspace => t.text("skills.workspace"),
                cosmo_core::skills::SkillSource::Plugin(p) => p.clone(),
            };
            let file = s.dir.as_ref().map(|d| d.join("SKILL.md")).filter(|f| f.is_file());
            let run = match file {
                Some(f) => Run::Do(format!("open {}", f.display())),
                None => Run::Do(format!("skill {}", s.name)),
            };
            items.push(MenuItem::new(s.name.clone(), format!("{from} · {}", cosmo_core::session::history::one_line(&s.description, 70)), None, run));
        }
        self.m.menu = Some(Menu::searchable(t.text("menu.skills"), items, &t));
    }

    fn plugins_menu(&mut self) {
        let t = self.t.clone();
        let list = Home::user().list();
        let mut items: Vec<MenuItem> = list
            .iter()
            .map(|p| {
                let on = if p.entry.enabled { t.text("plugins.on") } else { t.text("plugins.off") };
                let from = p.entry.source.github_label().unwrap_or_else(|| crate::theme::user::pretty(&p.entry.root));
                MenuItem::new(format!("{} {}", p.entry.name, p.entry.version), format!("{on} · {from}"), None, Run::Do(format!("plugin {}", p.entry.id)))
            })
            .collect();
        items.push(MenuItem::new(t.text("plugins.add"), t.text("plugins.add_about"), Some('a'), Run::Type("plugins add ".into())));
        if list.is_empty() {
            self.m.say(Level::Info, t.text("plugins.none"));
        }
        self.m.menu = Some(Menu::searchable(t.text("menu.plugins"), items, &t));
    }

    /// Reads a plugin (from GitHub, or a folder; `update`: an installed one's
    /// newer version) off this thread, then asks before installing it.
    fn plugin_prepare(&mut self, spec: String, update: Option<String>) {
        self.m.say(Level::Info, self.t.text("notice.working"));
        let base = self.live.as_ref().map(|l| l.e.root().to_path_buf()).unwrap_or_default();
        self.background(
            move || -> anyhow::Result<Option<Prepared>> {
                let home = Home::user();
                if let Some(id) = update {
                    return home.prepare_update(&id);
                }
                let dir = folder(&spec, &base);
                if dir.is_dir() { home.prepare_link(&dir).map(Some) } else { home.prepare_install(&spec, None).map(Some) }
            },
            |app, r| match r {
                Ok(Some(p)) => app.ask_plugin(p),
                Ok(None) => app.m.say(Level::Info, app.t.text("plugins.up_to_date").replace("{name}", "")),
                Err(e) => app.m.say(Level::Err, format!("{e:#}")),
            },
        );
    }

    /// What the plugin would run, and the question.
    fn ask_plugin(&mut self, p: Prepared) {
        let t = self.t.clone();
        let dim = Style::default().fg(t.c("dim").color());
        let mut lines = vec![Line::from(cosmo_core::session::history::one_line(&p.manifest.description, 90)), Line::from("")];
        let preview = p.preview();
        if !preview.is_empty() {
            lines.push(Line::from(t.text("plugins.install_note")));
            for l in preview.iter().take(14) {
                let what = if l.title.is_empty() { l.name.clone() } else { format!("{} ({})", l.title, l.name) };
                lines.push(Line::styled(format!("  {what}: {}", cosmo_core::session::history::one_line(&l.command, 70)), dim));
            }
        }
        for w in p.warnings.iter().take(4) {
            lines.push(Line::styled(format!("! {w}"), Style::default().fg(t.c("warn").color())));
        }
        let title = fill(&t, "plugins.install_title", &[("name", p.manifest.name.clone()), ("version", p.manifest.version.clone())]);
        self.extra.plugin = Some(p);
        self.ask(title, lines, (t.text("plugins.install_yes"), t.text("trust.no")), Confirm::InstallPlugin);
    }

    // ---- Linear and Jira ---------------------------------------------------------

    fn sources(&mut self, words: String) {
        let t = self.t.clone();
        let all = Integrations::load();
        let (lin, jir) = (all.get(integ::Provider::Linear).is_some(), all.get(integ::Provider::Jira).is_some());
        if !lin && !jir {
            let dim = Style::default().fg(t.c("dim").color());
            let lines = vec![Line::from(t.text("sources.none")), Line::from(""), Line::styled(t.text("sources.how_linear"), dim), Line::styled(t.text("sources.how_jira"), dim)];
            return self.info(t.text("sources.none_title"), lines);
        }
        self.m.say(Level::Info, t.text("notice.reading"));
        self.background(
            move || {
                let q = words.trim().to_string();
                let lin = lin.then(|| -> Result<Vec<linear::Issue>, String> {
                    let cred = integ::credential(&Keychain, integ::Provider::Linear).map_err(|e| e.message())?;
                    let c = linear::Client::new(&Ureq, &cred.secret);
                    if q.is_empty() { c.issues(linear::Filter::Assigned, None, PAGE, None).map(|p| p.issues) } else { c.search(&q, PAGE) }.map_err(|e| e.message())
                });
                let jir = jir.then(|| -> Result<Vec<(jira::Issue, String)>, String> {
                    let cred = integ::credential(&Keychain, integ::Provider::Jira).map_err(|e| e.message())?;
                    let c = jira::Client::new(&Ureq, &cred.conn, &cred.secret);
                    let site = cred.conn.url.trim_end_matches('/').to_string();
                    let list = if q.is_empty() { c.list(jira::Filter::default(), PAGE) } else { jira::search_input(&c, &q, PAGE).map(|(v, _)| v) }.map_err(|e| e.message())?;
                    Ok(list.into_iter().map(|i| (i, site.clone())).collect())
                });
                (lin, jir)
            },
            |app, (lin, jir)| {
                let mut items = vec![];
                let mut errors = vec![];
                match lin {
                    Some(Ok(list)) => {
                        for (i, is) in list.iter().enumerate() {
                            let detail = format!("Linear · {} · {} · {}", is.state_name(), linear::priority_label(is.priority), is.assignee_name());
                            items.push(MenuItem::new(format!("{} {}", is.identifier, cosmo_core::session::history::one_line(&is.title, 60)), detail, None, Run::Do(format!("lin {i}"))));
                        }
                        app.extra.linear = list;
                    }
                    Some(Err(e)) => errors.push(format!("Linear: {e}")),
                    None => {}
                }
                match jir {
                    Some(Ok(list)) => {
                        for (i, (is, _)) in list.iter().enumerate() {
                            let detail = format!("Jira · {} · {} · {}", is.status, is.priority, is.assignee);
                            items.push(MenuItem::new(format!("{} {}", is.key, cosmo_core::session::history::one_line(&is.summary, 60)), detail, None, Run::Do(format!("jira {i}"))));
                        }
                        app.extra.jira = list;
                    }
                    Some(Err(e)) => errors.push(format!("Jira: {e}")),
                    None => {}
                }
                for e in errors {
                    app.m.say(Level::Err, e);
                }
                if items.is_empty() {
                    return app.m.say(Level::Info, app.t.text("gh.none"));
                }
                app.m.menu = Some(Menu::searchable(app.t.text("menu.sources"), items, &app.t));
            },
        );
    }

    // ---- machines and accounts ------------------------------------------------

    fn machines_menu(&mut self) {
        let t = self.t.clone();
        let list = MachineStore::user().list();
        if list.is_empty() {
            return self.m.say(Level::Info, t.text("machines.none"));
        }
        let items = list.iter().map(|m| MenuItem::new(m.label.clone(), m.describe(), None, Run::Do(format!("machine {}", m.id)))).collect();
        self.m.menu = Some(Menu::searchable(t.text("menu.machines"), items, &t));
    }

    fn accounts_menu(&mut self) {
        let t = self.t.clone();
        let all = accounts::get();
        let mut items = vec![];
        for p in Provider::here() {
            let label = accounts::provider_label(p);
            let active = all.active(p).map(|a| a.id.clone());
            let own = if active.is_none() { format!(" · {}", t.text("account.in_use")) } else { String::new() };
            items.push(MenuItem::new(format!("{label} · {}", t.text("account.own")), format!("{}{own}", t.text("account.own_about")), None, Run::Do(format!("account-use {} -", p.key()))));
            for a in all.of(p) {
                let home = accounts::home(a);
                let who = match p {
                    Provider::Claude => accounts::claude_email(&home),
                    _ => None,
                };
                let state = if accounts::signed_in(a, &home) { who.unwrap_or_default() } else { t.text("account.signed_out") };
                let used = if active.as_deref() == Some(a.id.as_str()) { format!(" · {}", t.text("account.in_use")) } else { String::new() };
                items.push(MenuItem::new(format!("{label} · {}", a.label), format!("{state}{used}"), None, Run::Do(format!("account {}", a.id))));
            }
            items.push(MenuItem::new(fill(&t, "account.add", &[("provider", label.to_string())]), t.text("account.add_about"), None, Run::Do(format!("account-add {}", p.key()))));
        }
        self.m.menu = Some(Menu::new(t.text("menu.accounts"), items, None));
    }

    /// The agent's sign-in, in a terminal listed with the sessions.
    fn sign_in(&mut self, p: Provider, account: Option<String>) {
        let t = self.t.clone();
        let Some(l) = self.live.as_mut() else { return };
        let kind = p.agent();
        if let Some(a) = account.as_deref().and_then(|id| accounts::get().get(id).cloned()) {
            let home = accounts::home(&a);
            if let Err(e) = accounts::prepare_home(&a, &home, &p.system_home()) {
                return self.m.say(Level::Err, format!("{e:#}"));
            }
        }
        let settings = l.e.config.provider(kind);
        let program = cosmo_core::providers::resolve_command(&settings);
        let env = cosmo_core::agent_auth::command_env(kind, &settings, account.as_deref());
        let Some(launch) = cosmo_core::agent_auth::launch(kind, cosmo_core::agent_auth::Action::Login, &program, env) else {
            return self.m.say(Level::Warn, fill(&t, "account.no_login", &[("agent", kind.label().to_string())]));
        };
        let cwd = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
        match cosmo_core::term::TermSession::spawn(&launch.program, &launch.args, &cwd, &launch.env, 100, 30) {
            Ok(session) => {
                let id = cosmo_core::model::new_id("login");
                let title = fill(&t, "account.login_title", &[("provider", accounts::provider_label(p).to_string())]);
                l.logins.push(Login { id: id.clone(), title, agent: kind.label().to_string(), account, provider: Some(p), session, pane: false });
                l.select_next = Some(id);
                self.m.set_tab(Tab::Sessions);
            }
            Err(e) => self.m.say(Level::Err, format!("{}: {e:#}", launch.program)),
        }
    }

    // ---- picks from the lists ---------------------------------------------------

    /// A pick from this module's lists; false: not one of them.
    pub(super) fn act_extra(&mut self, verb: &str, arg: &str) -> bool {
        let t = self.t.clone();
        let n: usize = arg.split_whitespace().next().and_then(|a| a.parse().ok()).unwrap_or(usize::MAX);
        match verb {
            "auto" => self.automation_menu(arg),
            "auto-run" => {
                let Some(l) = self.live.as_mut() else { return true };
                match crate::automate::run_now(&mut l.e, &t, arg, None) {
                    Ok(run) => {
                        if let Some(id) = run.session {
                            l.select_next = Some(id);
                            self.m.set_tab(Tab::Sessions);
                        }
                        self.m.say(Level::Ok, fill(&t, "auto.started", &[("name", run.title)]));
                    }
                    Err(e) => self.m.say(Level::Err, e),
                }
            }
            "auto-toggle" => {
                let r = automations::update(|b| {
                    let on = b.get(arg).is_some_and(|a| !a.enabled);
                    b.set_enabled(arg, on, cosmo_core::model::now())
                });
                match r {
                    Ok(Ok(a)) => self.m.say(Level::Ok, format!("{}: {}", a.name, if a.enabled { fill(&t, "auto.next", &[("when", when(a.next_run_at))]) } else { t.text("auto.paused") })),
                    Ok(Err(e)) | Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
                if let Some(l) = self.live.as_mut() {
                    l.sched.kick = true;
                }
            }
            "auto-runs" => {
                let book = automations::load();
                let Some(a) = book.get(arg) else { return true };
                let runs = book.runs_of(arg);
                if runs.is_empty() {
                    self.m.say(Level::Info, t.text("auto.no_runs"));
                    return true;
                }
                let items = runs
                    .iter()
                    .rev()
                    .take(40)
                    .map(|r| {
                        let detail = r.error.clone().unwrap_or_else(|| r.session.clone().unwrap_or_default());
                        let run = match &r.session {
                            Some(s) => Run::Do(format!("show {s}")),
                            None => Run::Do(String::new()),
                        };
                        MenuItem { danger: r.status.failed(), ..MenuItem::new(format!("{} · {}", when(r.listed_at()), r.status.key()), detail, None, run) }
                    })
                    .collect();
                self.m.menu = Some(Menu::new(format!("{} · {}", a.name, t.text("auto.runs")), items, None));
            }
            "auto-delete" => {
                let Some(a) = automations::load().get(arg).cloned() else { return true };
                let lines = vec![Line::from(fill(&t, "auto.delete_question", &[("name", a.name.clone())]))];
                self.ask(t.text("auto.delete_title"), lines, (t.text("auto.delete"), t.text("trust.no")), Confirm::DeleteAutomation(a.id));
            }
            "show" => {
                if let Some(l) = self.live.as_mut()
                    && l.ids.iter().any(|i| i == arg)
                {
                    l.select_next = Some(arg.to_string());
                    self.m.set_tab(Tab::Sessions);
                }
            }
            "mcp" => {
                let Some(l) = self.live.as_ref() else { return true };
                let Some(s) = McpStore::user().get(arg) else { return true };
                let on = s.workspaces.is_on(Some(&mcp::workspace_key(l.e.root())));
                let toggle = if on { t.text("mcp.turn_off") } else { t.text("mcp.turn_on") };
                let items = vec![
                    MenuItem::new(toggle, s.detail(), Some('t'), Run::Do(format!("mcp-ws {}", s.id))),
                    MenuItem { danger: true, ..MenuItem::new(t.text("mcp.remove"), String::new(), Some('d'), Run::Do(format!("mcp-rm {}", s.id))) },
                ];
                self.m.menu = Some(Menu::new(s.name, items, None));
            }
            "mcp-ws" => {
                let Some(l) = self.live.as_ref() else { return true };
                let key = mcp::workspace_key(l.e.root());
                let store = McpStore::user();
                let Some(s) = store.get(arg) else { return true };
                let on = !s.workspaces.is_on(Some(&key));
                match store.set_workspace(&s.id, &key, on) {
                    Ok(s) => self.m.say(Level::Ok, format!("{}: {}", s.name, if on { t.text("mcp.on_here") } else { t.text("mcp.off_here") })),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "mcp-rm" => match McpStore::user().remove(arg) {
                Ok(s) => self.m.say(Level::Ok, fill(&t, "mcp.removed", &[("name", s.name)])),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            "skill" => {
                if let Some(s) = cosmo_core::skills::built_in().into_iter().find(|s| s.name == arg) {
                    let text = format!("---\nname: {}\ndescription: {}\n---\n\n{}", s.name, s.description, s.body);
                    self.show_skill(&s.name, &text);
                }
            }
            "skills-install" => {
                self.m.say(Level::Info, t.text("notice.working"));
                self.background(
                    || skill_places::plan_global(skill_places::Mode::Install).and_then(|p| skill_places::apply(&p, &Default::default())),
                    |app, r| match r {
                        Ok(rep) => {
                            let v = [("written", rep.written.to_string()), ("linked", rep.linked.to_string()), ("unchanged", rep.unchanged.to_string())];
                            app.m.say(Level::Ok, fill(&app.t, "skills.placed", &v));
                        }
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            "skills-uninstall" => match skill_places::uninstall_global() {
                Ok(rep) => self.m.say(Level::Ok, fill(&t, "skills.removed", &[("removed", rep.removed.to_string())])),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            "plugin" => {
                let Some(p) = Home::user().list().into_iter().find(|p| p.entry.id == arg) else { return true };
                let toggle = if p.entry.enabled { t.text("plugins.disable") } else { t.text("plugins.enable") };
                let mut items = vec![];
                // What it offers: its actions, its panes (a terminal here).
                if p.entry.enabled {
                    for a in cosmo_core::plugin_runtime::runnable_actions(&Home::user()).into_iter().filter(|a| a.plugin_id == arg) {
                        items.push(MenuItem::new(a.action.title.clone(), a.action.description.clone().unwrap_or_default(), None, Run::Do(format!("plugin-action {}", a.qualified_id()))));
                    }
                    for x in cosmo_core::plugin_runtime::panes(&Home::user()).into_iter().filter(|x| x.plugin_id == arg) {
                        items.push(MenuItem::new(x.pane.title.clone(), t.text("plugins.pane"), None, Run::Do(format!("plugin-pane {arg} {}", x.pane.id))));
                    }
                }
                items.push(MenuItem::new(toggle, String::new(), Some('t'), Run::Do(format!("plugin-toggle {arg}"))));
                if p.entry.source.github().is_some() {
                    items.push(MenuItem::new(t.text("plugins.update"), p.entry.source.github_label().unwrap_or_default(), Some('u'), Run::Do(format!("plugin-update {arg}"))));
                }
                items.push(MenuItem::new(t.text("plugins.log"), String::new(), Some('l'), Run::Do(format!("plugin-log {arg}"))));
                items.push(MenuItem { danger: true, ..MenuItem::new(t.text("plugins.remove"), String::new(), Some('d'), Run::Do(format!("plugin-rm {arg}"))) });
                self.m.menu = Some(Menu::new(format!("{} {}", p.entry.name, p.entry.version), items, None));
            }
            "plugin-toggle" => {
                let home = Home::user();
                let Some(p) = home.list().into_iter().find(|p| p.entry.id == arg) else { return true };
                match home.set_enabled(arg, !p.entry.enabled) {
                    Ok(()) => self.m.say(Level::Ok, format!("{}: {}", p.entry.name, if p.entry.enabled { t.text("plugins.off") } else { t.text("plugins.on") })),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "plugin-action" => {
                let root = self.live.as_ref().map(|l| l.e.root().to_path_buf()).unwrap_or_default();
                match cosmo_core::plugin_runtime::find_action(&Home::user(), None, arg) {
                    Ok(a) => {
                        cosmo_core::plugin_runtime::invoke(&a, cosmo_core::plugin_runtime::Context::for_workspace(&root).source("tui"));
                        self.m.say(Level::Ok, fill(&t, "plugins.ran", &[("name", a.action.title)]));
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "plugin-pane" => {
                let Some(l) = self.live.as_mut() else { return true };
                let (plugin, entry) = arg.split_once(' ').unwrap_or((arg, ""));
                let ctx = cosmo_core::plugin_runtime::Context::for_workspace(l.e.root()).source("tui");
                let started = cosmo_core::plugin_runtime::pane_launch(&Home::user(), plugin, entry, None, &ctx)
                    .and_then(|p| cosmo_core::term::TermSession::spawn(&p.program, &p.args, &p.cwd, &p.env, 100, 30).map(|s| (p.title, s)));
                match started {
                    Ok((title, session)) => {
                        let id = cosmo_core::model::new_id("pane");
                        l.logins.push(Login { id: id.clone(), title, agent: plugin.to_string(), account: None, provider: None, session, pane: true });
                        l.select_next = Some(id);
                        self.m.set_tab(Tab::Sessions);
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "plugin-update" => self.plugin_prepare(String::new(), Some(arg.to_string())),
            "plugin-log" => {
                let log = Home::user().read_log(arg);
                self.show_skill(&format!("{arg}.log"), &log);
            }
            "plugin-rm" => {
                let Some(p) = Home::user().list().into_iter().find(|p| p.entry.id == arg) else { return true };
                let lines = vec![Line::from(fill(&t, "plugins.remove_question", &[("name", p.entry.name.clone())]))];
                self.ask(t.text("plugins.remove_title"), lines, (t.text("plugins.remove"), t.text("trust.no")), Confirm::RemovePlugin(arg.to_string()));
            }
            "lin" | "jira" => {
                let (title, url) = if verb == "lin" {
                    let Some(is) = self.extra.linear.get(n) else { return true };
                    (format!("{} {}", is.identifier, is.title), is.url.clone())
                } else {
                    let Some((is, site)) = self.extra.jira.get(n) else { return true };
                    (format!("{} {}", is.key, is.summary), format!("{site}/browse/{}", is.key))
                };
                let items = vec![
                    MenuItem::new(t.text("sources.hand_over"), t.text("gh.hand_over_about"), Some('h'), Run::Do(format!("{verb}-go {n}"))),
                    MenuItem::new(t.text("sources.open"), url.clone(), Some('o'), Run::Do(format!("url {url}"))),
                ];
                self.m.menu = Some(Menu::new(cosmo_core::session::history::one_line(&title, 60), items, None));
            }
            "lin-go" => {
                let Some(is) = self.extra.linear.get(n).cloned() else { return true };
                self.m.say(Level::Info, t.text("notice.reading"));
                self.background(
                    move || -> Result<linear::IssueDetail, String> {
                        let cred = integ::credential(&Keychain, integ::Provider::Linear).map_err(|e| e.message())?;
                        linear::Client::new(&Ureq, &cred.secret).issue(&is.id).map_err(|e| e.message())
                    },
                    |app, r| match r {
                        Ok(d) => app.hand_over(&format!("{} {}", d.issue.identifier, d.issue.title), &linear::task_prompt(&d)),
                        Err(e) => app.m.say(Level::Err, e),
                    },
                );
            }
            "jira-go" => {
                let Some((is, _)) = self.extra.jira.get(n).cloned() else { return true };
                self.m.say(Level::Info, t.text("notice.reading"));
                self.background(
                    move || -> Result<jira::IssueDetail, String> {
                        let cred = integ::credential(&Keychain, integ::Provider::Jira).map_err(|e| e.message())?;
                        jira::Client::new(&Ureq, &cred.conn, &cred.secret).issue(&is.key).map_err(|e| e.message())
                    },
                    |app, r| match r {
                        Ok(d) => app.hand_over(&format!("{} {}", d.issue.key, d.issue.summary), &jira::task_prompt(&d)),
                        Err(e) => app.m.say(Level::Err, e),
                    },
                );
            }
            "machine" => {
                let Some(m) = MachineStore::user().find(arg) else { return true };
                let items = vec![
                    MenuItem::new(t.text("machines.open"), m.describe(), Some('o'), Run::Do(format!("machine-open {}", m.id))),
                    MenuItem { danger: true, ..MenuItem::new(t.text("machines.remove"), String::new(), Some('d'), Run::Do(format!("machine-rm {}", m.id))) },
                ];
                self.m.menu = Some(Menu::new(m.label, items, None));
            }
            "machine-open" => {
                let Some(m) = MachineStore::user().find(arg) else { return true };
                self.ask_line(fill(&t, "machines.folder", &[("name", m.label)]), false, Ask::RemoteFolder(arg.to_string()));
                self.m.cmdline = Some("~".into());
            }
            "machine-rm" => match MachineStore::user().remove(arg) {
                Ok(m) => self.m.say(Level::Ok, fill(&t, "machines.removed", &[("name", m.label)])),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            "account" => {
                let Some(a) = accounts::get().get(arg).cloned() else { return true };
                let items = vec![
                    MenuItem::new(t.text("account.use"), String::new(), Some('u'), Run::Do(format!("account-use {} {}", a.provider.key(), a.id))),
                    MenuItem::new(t.text("account.sign_in"), String::new(), Some('s'), Run::Do(format!("account-login {}", a.id))),
                    MenuItem { danger: true, ..MenuItem::new(t.text("account.remove"), String::new(), Some('d'), Run::Do(format!("account-rm {}", a.id))) },
                ];
                self.m.menu = Some(Menu::new(format!("{} · {}", accounts::provider_label(a.provider), a.label), items, None));
            }
            "account-use" => {
                let (key, id) = arg.split_once(' ').unwrap_or((arg, "-"));
                let Some(p) = Provider::here().find(|p| p.key() == key) else { return true };
                let id = (id != "-").then(|| id.to_string());
                let name = id.as_deref().and_then(|i| accounts::get().get(i).map(|a| a.label.clone())).unwrap_or_else(|| t.text("account.own"));
                match accounts::update(|a| a.set_active(p, id.as_deref())) {
                    Ok(()) => self.m.say(Level::Ok, fill(&t, "account.using", &[("provider", accounts::provider_label(p).to_string()), ("account", name)])),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "account-add" => {
                let Some(p) = Provider::here().find(|p| p.key() == arg) else { return true };
                let n = accounts::get().of(p).count() + 1;
                let label = fill(&t, "account.label", &[("n", n.to_string())]);
                match accounts::update(|a| a.add(p, &label)) {
                    Ok(a) => self.sign_in(p, Some(a.id)),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "account-login" => {
                let Some(a) = accounts::get().get(arg).cloned() else { return true };
                self.sign_in(a.provider, Some(a.id));
            }
            "account-rm" => {
                let removed = accounts::update(|all| all.remove(arg));
                match removed {
                    Ok(Some(a)) => {
                        _ = accounts::delete_home(&accounts::home(&a));
                        self.m.say(Level::Ok, fill(&t, "account.removed", &[("account", a.label)]));
                    }
                    Ok(None) => {}
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            "ws" => {
                if let Some(dir) = self.extra.recent.get(n).cloned() {
                    self.switch_workspace(dir);
                }
            }
            _ => return false,
        }
        true
    }

    /// A text shown in Neovim (a skill, a log).
    fn show_skill(&mut self, name: &str, text: &str) {
        let dir = std::env::temp_dir().join("cosmo-nerd-tui");
        let file = dir.join(name.replace(['/', '\\', ' '], "-"));
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, text)) {
            Ok(()) => self.open_in_editor(&file, None),
            Err(e) => self.m.say(Level::Err, format!("{}: {e}", file.display())),
        }
    }

    /// This module's questions, answered yes.
    pub(super) fn confirmed_extra(&mut self, c: Confirm) {
        let t = self.t.clone();
        match c {
            Confirm::DeleteAutomation(id) => match automations::update(|b| b.remove(&id)) {
                Ok(Ok(a)) => self.m.say(Level::Ok, fill(&t, "auto.deleted", &[("name", a.name)])),
                Ok(Err(e)) | Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            Confirm::InstallPlugin => {
                let Some(p) = self.extra.plugin.take() else { return };
                self.m.say(Level::Info, t.text("notice.working"));
                self.background(
                    move || p.install(),
                    |app, r| match r {
                        Ok(i) => app.m.say(Level::Ok, fill(&app.t, "plugins.installed", &[("name", i.name)])),
                        Err(e) => app.m.say(Level::Err, format!("{e:#}")),
                    },
                );
            }
            Confirm::RemovePlugin(id) => match Home::user().remove(&id) {
                Ok(i) => self.m.say(Level::Ok, fill(&t, "plugins.removed", &[("name", i.name)])),
                Err(e) => self.m.say(Level::Err, format!("{e:#}")),
            },
            _ => {}
        }
    }

    /// The question about a plugin was answered no: what was read is dropped.
    pub(super) fn declined_extra(&mut self, c: &Confirm) {
        if matches!(c, Confirm::InstallPlugin) {
            self.extra.plugin = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_schedule;

    #[test]
    fn schedules_read_as_typed() {
        assert_eq!(parse_schedule("daily 09:30 check the build"), Some(("FREQ=DAILY;BYHOUR=9;BYMINUTE=30".into(), "check the build".into())));
        assert_eq!(parse_schedule("hourly :15 ping"), Some(("FREQ=HOURLY;BYMINUTE=15".into(), "ping".into())));
        assert!(parse_schedule("weekly fri 17:00 sum up the week").is_some_and(|(r, p)| r.contains("BYDAY=FR") && r.contains("BYHOUR=17") && p == "sum up the week"));
        assert_eq!(parse_schedule("\"0 9 * * 1-5\" stand up").map(|x| x.1), Some("stand up".into()));
        assert_eq!(parse_schedule("sometimes do it"), None);
    }
}
