//! The settings' Crews page, as the desktop app's crews: make one (blank or
//! from a template), name it, say where it works and how many of its
//! members run at once, and set each seat (the leader and every member: its
//! role, agent, model, effort, what it may do, standing instructions); start
//! it or delete it. Kept in the workspace's crews file, which the desktop
//! app reads too.
//!
//! Row ids: `crew-new`, `crew-tpl:<template>`, `crew:<crew>:<field>` and
//! `crew:<crew>:<seat>:<field>`, seat 0 being the leader.

use super::{App, Confirm};
use crate::ui::model::Level;
use crate::ui::sheet::Row;
use cosmo_core::crew::{self, Crew, Seat, Workplace};
use cosmo_core::providers::{AgentKind, Effort, Permission};

/// How many members may work at once: the choices.
const PARALLEL: &[u32] = &[1, 2, 3, 4, 5, 6, 8];

fn effort_name(e: Effort) -> String {
    format!("{e:?}").to_lowercase()
}

fn permission_name(p: Permission) -> String {
    match p {
        Permission::Inherit => "as the leader".into(),
        Permission::Cli => "the agent's own".into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn next<T: PartialEq + Clone>(all: &[T], cur: &T, back: bool) -> T {
    let i = all.iter().position(|x| x == cur).unwrap_or(0) as isize;
    let n = all.len().max(1) as isize;
    all[((i + if back { -1 } else { 1 }).rem_euclid(n)) as usize].clone()
}

impl App {
    /// The page's rows: what to make, then every crew of the workspace.
    pub(super) fn crew_rows(&self, rows: &mut Vec<Row>) {
        let t = &self.t;
        let Some(l) = self.live.as_ref() else {
            rows.push(Row::text(t.text("settings.preview")).tone("dim"));
            return;
        };
        rows.push(Row::text(t.text("crews.about")).tone("dim"));
        rows.push(Row::button("crew-new", t.text("crews.new"), t.text("crews.new_about")));
        for tpl in crew::templates() {
            let c = &tpl.crew;
            let members: Vec<String> = c.members.iter().map(|s| format!("{} ({})", s.role, s.agent.label())).collect();
            let about = self.text_n("crews.template_about", &[("leader", c.leader.agent.label().to_string()), ("members", members.join(", "))]);
            rows.push(Row::button(&format!("crew-tpl:{}", tpl.id), self.text_n("crews.template", &[("name", c.name.clone())]), about));
        }
        let crews = crew::load(&l.e.ws.store);
        if crews.is_empty() {
            rows.push(Row::text(t.text("crews.none")).tone("dim"));
        }
        for c in crews {
            let id = &c.id;
            let name = if c.name.is_empty() { t.text("crews.unnamed") } else { c.name.clone() };
            rows.push(Row::heading(name.clone()));
            rows.push(Row::button(&format!("crew:{id}:start"), t.text("crews.start"), t.text("crews.start_about")));
            rows.push(Row::input(&format!("crew:{id}:name"), t.text("crews.name"), c.name.clone(), String::new()));
            let place = match c.workplace {
                Workplace::Shared => t.text("crews.shared"),
                Workplace::Worktree => t.text("crews.worktrees"),
            };
            rows.push(Row::choice(&format!("crew:{id}:workplace"), t.text("crews.workplace"), place, t.text("crews.workplace_about")));
            rows.push(Row::choice(&format!("crew:{id}:parallel"), t.text("crews.parallel"), c.limits.max_parallel.to_string(), t.text("crews.parallel_about")));
            let seats = std::iter::once(&c.leader).chain(c.members.iter());
            for (n, s) in seats.enumerate() {
                let who = if n == 0 { t.text("crews.leader") } else { self.text_n("crews.member", &[("role", s.role.clone())]) };
                rows.push(Row::text(who).tone("accent"));
                if n > 0 {
                    rows.push(Row::input(&format!("crew:{id}:{n}:role"), t.text("crews.role"), s.role.clone(), t.text("crews.role_about")));
                }
                rows.push(Row::choice(&format!("crew:{id}:{n}:agent"), t.text("crews.agent"), s.agent.label().to_string(), String::new()));
                let model = if s.model.is_empty() { "default".to_string() } else { s.model.clone() };
                rows.push(Row::choice(&format!("crew:{id}:{n}:model"), t.text("crews.model"), model, String::new()));
                rows.push(Row::choice(&format!("crew:{id}:{n}:effort"), t.text("crews.effort"), effort_name(s.effort), String::new()));
                rows.push(Row::choice(&format!("crew:{id}:{n}:permission"), t.text("crews.permission"), permission_name(s.permission), t.text("crews.permission_about")));
                rows.push(Row::input(&format!("crew:{id}:{n}:instructions"), t.text("crews.instructions"), s.instructions.clone(), t.text("crews.instructions_about")));
                if n > 0 {
                    rows.push(Row::button(&format!("crew:{id}:{n}:remove"), self.text_n("crews.remove", &[("role", s.role.clone())]), String::new()));
                }
            }
            rows.push(Row::button(&format!("crew:{id}:add"), t.text("crews.add"), t.text("crews.add_about")));
            rows.push(Row::button(&format!("crew:{id}:delete"), self.text_n("crews.delete", &[("name", name)]), String::new()).danger());
        }
    }

    /// Changes one crew and saves it.
    fn crew_update(&mut self, id: &str, change: impl FnOnce(&mut Crew)) {
        let Some(l) = self.live.as_ref() else { return };
        let store = &l.e.ws.store;
        let Some(mut c) = crew::load(store).into_iter().find(|c| c.id == id) else { return };
        change(&mut c);
        if let Err(e) = crew::upsert(store, c) {
            self.m.say(Level::Err, format!("{e:#}"));
        }
    }

    /// A seat of a crew: 0 the leader, then the members.
    fn seat_mut(c: &mut Crew, n: usize) -> Option<&mut Seat> {
        if n == 0 { Some(&mut c.leader) } else { c.members.get_mut(n - 1) }
    }

    /// A crew row's button. True when `id` was one.
    pub(super) fn crew_button(&mut self, id: &str) -> bool {
        if id == "crew-new" {
            let start = String::new();
            self.sheet_ask_setting(self.t.text("crews.ask_name"), &start, "crew-new");
            return true;
        }
        if let Some(tpl) = id.strip_prefix("crew-tpl:") {
            let Some(t) = crew::templates().into_iter().find(|t| t.id == tpl) else { return true };
            // A fresh copy: its own id and badge.
            let c = Crew { id: cosmo_core::model::new_id("c"), badge: None, ..t.crew };
            let name = c.name.clone();
            self.crew_save_new(c, &name);
            return true;
        }
        let parts: Vec<&str> = id.split(':').collect();
        match parts.as_slice() {
            ["crew", cid, "start"] => {
                // What it should do, then it starts.
                self.m.settings = None;
                self.m.cmdline = Some(format!("crew {cid} "));
                self.m.prompt = Some(self.t.text("crews.ask_task"));
            }
            ["crew", cid, "add"] => {
                let agent = self.live.as_ref().map(|l| l.e.config.default_agent).unwrap_or(AgentKind::CLAUDE_CODE);
                self.crew_update(cid, |c| {
                    let role = (1..).map(|i| format!("member-{i}")).find(|r| c.members.iter().all(|s| s.role != *r)).unwrap_or_default();
                    c.members.push(Seat { role, agent, permission: Permission::Inherit, ..Seat::default() });
                });
            }
            ["crew", cid, n, "remove"] => {
                if let Ok(n) = n.parse::<usize>()
                    && n > 0
                {
                    self.crew_update(cid, |c| {
                        if n <= c.members.len() {
                            c.members.remove(n - 1);
                        }
                    });
                }
            }
            ["crew", cid, "delete"] => {
                let name = self.live.as_ref().and_then(|l| crew::load(&l.e.ws.store).into_iter().find(|c| c.id == *cid)).map(|c| c.name).unwrap_or_default();
                let (yes, no) = (self.t.text("crews.delete_yes"), self.t.text("crews.delete_no"));
                let q = self.text_n("crews.delete_q", &[("name", name)]);
                self.ask(q, vec![ratatui::text::Line::from(self.t.text("crews.delete_about"))], (yes, no), Confirm::DeleteCrew(cid.to_string()));
            }
            _ => return false,
        }
        true
    }

    /// A new crew kept; the page shows it, its name selected.
    fn crew_save_new(&mut self, c: Crew, name: &str) {
        let Some(l) = self.live.as_ref() else { return self.m.say(Level::Info, self.t.text("settings.preview")) };
        let row = format!("crew:{}:name", c.id);
        match crew::upsert(&l.e.ws.store, c) {
            Ok(()) => {
                let said = self.text_n("crews.made", &[("name", name.to_string())]);
                self.m.say(Level::Ok, said);
                self.settings_refresh();
                if let Some(s) = self.m.settings.as_mut()
                    && let Some(i) = s.rows.iter().position(|r| r.id == row)
                {
                    s.sel = i;
                }
            }
            Err(e) => self.m.say(Level::Err, format!("{e:#}")),
        }
    }

    pub(super) fn crew_delete(&mut self, id: &str) {
        let Some(l) = self.live.as_ref() else { return };
        if let Err(e) = crew::remove(&l.e.ws.store, id) {
            self.m.say(Level::Err, format!("{e:#}"));
        }
        self.settings_refresh();
    }

    /// A crew row's value stepped (left / right, enter). True when `id`
    /// was one.
    pub(super) fn crew_change(&mut self, id: &str, back: bool) -> bool {
        let parts: Vec<&str> = id.split(':').collect();
        let Some(l) = self.live.as_ref() else { return id.starts_with("crew") };
        // The agents to choose from: those installed (and the one chosen).
        let agents: Vec<AgentKind> = l.e.agents().into_iter().filter(|a| a.installed != Some(false)).map(|a| a.kind).collect();
        let config = l.e.config.clone();
        match parts.as_slice() {
            ["crew", cid, "workplace"] => self.crew_update(cid, |c| {
                c.workplace = if c.workplace == Workplace::Shared { Workplace::Worktree } else { Workplace::Shared };
            }),
            ["crew", cid, "parallel"] => self.crew_update(cid, |c| c.limits.max_parallel = next(PARALLEL, &c.limits.max_parallel, back)),
            ["crew", cid, n, field] => {
                let Ok(n) = n.parse::<usize>() else { return true };
                let field = field.to_string();
                self.crew_update(cid, |c| {
                    let Some(s) = Self::seat_mut(c, n) else { return };
                    match field.as_str() {
                        "agent" => {
                            let mut all = agents.clone();
                            if !all.contains(&s.agent) {
                                all.insert(0, s.agent);
                            }
                            s.agent = next(&all, &s.agent, back);
                            // Another agent's models: its own choice first.
                            s.model = "default".into();
                        }
                        "model" => {
                            let mut all = vec!["default".to_string()];
                            all.extend(config.provider(s.agent).model_choices().into_iter().map(|m| m.id));
                            let cur = if s.model.is_empty() { "default".to_string() } else { s.model.clone() };
                            s.model = next(&all, &cur, back);
                        }
                        "effort" => s.effort = next(&Effort::ALL, &s.effort, back),
                        "permission" => {
                            let all: &[Permission] = if n == 0 { &Permission::LEADER } else { &Permission::MEMBER };
                            s.permission = next(all, &s.permission, back);
                        }
                        _ => {}
                    }
                });
            }
            _ => return id.starts_with("crew"),
        }
        true
    }

    /// A crew row's text typed in. True when `id` was one.
    pub(super) fn crew_typed(&mut self, id: &str, line: &str) -> bool {
        if id == "crew-new" {
            if line.is_empty() {
                return true;
            }
            let agent = self.live.as_ref().map(|l| l.e.config.default_agent).unwrap_or(AgentKind::CLAUDE_CODE);
            let c = Crew { name: line.to_string(), leader: Seat { agent, ..Seat::default() }, ..Crew::default() };
            self.crew_save_new(c, line);
            self.settings_refresh();
            return true;
        }
        let parts: Vec<&str> = id.split(':').collect();
        let line = line.to_string();
        match parts.as_slice() {
            ["crew", cid, "name"] => self.crew_update(cid, |c| c.name = line),
            ["crew", cid, n, field] => {
                let Ok(n) = n.parse::<usize>() else { return true };
                let field = field.to_string();
                self.crew_update(cid, |c| {
                    // A role is the member's name in the crew: one word, its own.
                    let taken: Vec<String> = c.members.iter().enumerate().filter(|(i, _)| i + 1 != n).map(|(_, s)| s.role.clone()).collect();
                    let Some(s) = Self::seat_mut(c, n) else { return };
                    match field.as_str() {
                        "role" => {
                            let role = line.split_whitespace().collect::<Vec<_>>().join("-");
                            if !role.is_empty() && role != "lead" && !taken.contains(&role) {
                                s.role = role;
                            }
                        }
                        "instructions" => s.instructions = line,
                        _ => {}
                    }
                });
            }
            _ => return id.starts_with("crew"),
        }
        self.settings_refresh();
        true
    }
}
