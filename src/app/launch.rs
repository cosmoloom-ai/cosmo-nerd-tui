//! The new-session tree (`n`): every way to start one. **Agents**, each
//! with the model and reasoning effort its sessions get (picked in the
//! tree, kept until the TUI ends); **Crews**, and a new one, blank or from
//! a template; a **terminal**; a **past session** to resume.
//!
//! Node ids: `agents`, `agent:<id>` (`:model`, `:model:<model>`, `:effort`,
//! `:effort:<effort>`, `:start`), `agents-missing` (the agents not
//! installed, as leaves), `crews`, `crew:<id>`, `crew-new`
//! (`:blank`, `:<template>`), `shell`, `history`.

use super::App;
use crate::theme::Icons;
use crate::ui::model::{Menu, MenuItem, Run};
use crate::ui::mouse::Act;
use cosmo_core::crew;
use cosmo_core::config::ProviderSettings;
use cosmo_core::providers::{AgentKind, Effort, EffortFlag, models};

fn effort_name(e: Effort) -> String {
    format!("{e:?}").to_lowercase()
}

/// What the agent is started with for an effort level on `model`, as
/// Cosmo's launch does it (None: the model's own level, no argument). A
/// model listed with its levels (Codex, OpenCode) gets its own name for
/// the level (`max`, else `xhigh`); OpenCode takes it as the model's
/// variant (`provider/model#high`).
fn effort_arg(p: &ProviderSettings, model: &str, e: Effort) -> Option<String> {
    let levels = if model == "default" { &[][..] } else { p.model_efforts(model) };
    let flag = p.kind.spec().effort;
    let level = if levels.is_empty() {
        let max = match flag? {
            EffortFlag::Value { max, .. } | EffortFlag::CodexConfig { max } => max,
        };
        match e {
            Effort::Default => return None,
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Max => max,
        }
    } else {
        models::variant_for(levels, e)?
    };
    Some(match flag {
        Some(EffortFlag::Value { flag, .. }) => format!("{flag} {level}"),
        Some(EffortFlag::CodexConfig { .. }) => format!("-c model_reasoning_effort={level}"),
        None => format!("{model}#{level}"),
    })
}

fn node(id: impl Into<String>, depth: u8, fold: Option<bool>, item: MenuItem) -> MenuItem {
    MenuItem::node(id, depth, fold, item)
}

impl App {
    fn ascii(&self) -> bool {
        self.t.icons == Icons::Ascii
    }

    /// `n`: the tree, at the sessions list; the first agent there is
    /// selected (enter starts it). In the preview: `:hire` to finish.
    pub(super) fn open_launcher(&mut self) {
        let Some((nodes, first)) = self.launcher_nodes() else {
            self.m.cmdline = Some("hire ".into());
            return;
        };
        let at = self.m.hits.rect_of(&Act::Session(self.m.selected)).map(|r| (r.x + 2, r.y + 1));
        let mut mn = Menu::tree(self.t.text("menu.agents"), nodes, at, self.ascii());
        mn.footer = self.launcher_footer();
        if let Some(id) = first {
            mn.select(&id);
        }
        self.m.menu = Some(mn);
    }

    /// The keys of a tree, under it.
    fn launcher_footer(&self) -> Vec<ratatui::text::Line<'static>> {
        let km = &self.m.keymap;
        let first = |a: &str| km.labels(a).into_iter().next().unwrap_or_default();
        let line = self.t.text_with("menu.tree_keys", &|k| match k {
            "pick" => Some(first("menu.pick")),
            "open" => Some(first("menu.open")),
            "fold" => Some(first("menu.fold")),
            _ => None,
        });
        vec![ratatui::text::Line::styled(line, ratatui::style::Style::default().fg(self.t.c("dim").color()))]
    }

    /// Every node, and the first agent installed (to select).
    fn launcher_nodes(&self) -> Option<(Vec<MenuItem>, Option<String>)> {
        let l = self.live.as_ref()?;
        let t = &self.t;
        let mut agents = l.e.agents();
        agents.sort_by_key(|a| a.installed == Some(false));
        let first = agents.iter().find(|a| a.installed != Some(false)).or(agents.first()).map(|a| format!("agent:{}", a.id));
        // The choice in use (in words: an ASCII theme's tick is a `+`, as a
        // closed branch's mark).
        let mark = |on: bool| if on { format!(" · {}", t.text("menu.tree_now")) } else { String::new() };
        let (ready, missing): (Vec<_>, Vec<_>) = agents.iter().partition(|a| a.installed != Some(false));
        let mut v = vec![node("agents", 0, Some(true), MenuItem::new(t.text("menu.tree_agents"), ready.len().to_string(), None, Run::Fold))];
        for (i, a) in ready.iter().enumerate() {
            let id = format!("agent:{}", a.id);
            let (model, effort) = l.picks.get(&a.kind).cloned().unwrap_or_else(|| ("default".into(), Effort::Default));
            let p = l.e.config.provider(a.kind);
            let choices = p.model_choices();
            let model_label = if model == "default" { t.text("menu.tree_default") } else { choices.iter().find(|c| c.id == model).map(|c| c.label.clone()).unwrap_or_else(|| model.clone()) };
            // As the app's launcher: a model to pick where the agent takes
            // `--model`; the effort levels the picked model takes (Codex and
            // OpenCode list them for each model; an agent with an effort
            // flag takes all; none: no Effort).
            let efforts = p.effort_choices(&model);
            let (takes_model, takes_effort) = (a.kind.spec().model_flag.is_some(), !efforts.is_empty());
            // What its sessions get, said in full beside it.
            let model_said = if model == "default" { t.text("menu.tree_default_model") } else { model_label.clone() };
            let effort_said = if effort == Effort::Default { t.text("menu.tree_default_effort") } else { t.text_with("menu.tree_effort_said", &|k| (k == "effort").then(|| effort_name(effort))) };
            let chosen = [takes_model.then_some(model_said), takes_effort.then_some(effort_said)].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let key = char::from_digit(i as u32 + 1, 10).filter(|_| i < 9);
            let start = Run::Do(format!("new-session {}", a.id));
            let fold = (takes_model || takes_effort).then_some(false);
            v.push(node(&id, 1, fold, MenuItem::new(a.label, chosen.clone(), key, start.clone())));
            if takes_model {
                // Its model: the agent's own, or one of its list.
                v.push(node(format!("{id}:model"), 2, Some(false), MenuItem::new(t.text("menu.tree_model"), model_label.clone(), None, Run::Fold)));
                v.push(node(format!("{id}:model:default"), 3, None, MenuItem::new(t.text("menu.tree_default"), format!("{}{}", t.text("menu.tree_default_about"), mark(model == "default")), None, Run::Set(format!("pick-model {} default", a.id)))));
                for c in &choices {
                    v.push(node(format!("{id}:model:{}", c.id), 3, None, MenuItem::new(c.label.clone(), format!("{}{}", c.id, mark(model == c.id)), None, Run::Set(format!("pick-model {} {}", a.id, c.id)))));
                }
            }
            if takes_effort {
                v.push(node(format!("{id}:effort"), 2, Some(false), MenuItem::new(t.text("menu.tree_effort"), effort_name(effort), None, Run::Fold)));
                // The model's own level, when its listing says which.
                let own = p.listed_model(&model).and_then(|m| m.default_effort.clone());
                for e in efforts {
                    // What the agent is given (Codex without a listed model:
                    // its max is high, the highest every model takes).
                    let about = effort_arg(&p, &model, e).unwrap_or_else(|| match &own {
                        Some(level) => t.text_with("menu.tree_effort_model", &|k| (k == "level").then(|| level.clone())),
                        None => t.text("menu.tree_effort_default"),
                    });
                    v.push(node(format!("{id}:effort:{}", effort_name(e)), 3, None, MenuItem::new(effort_name(e), format!("{about}{}", mark(effort == e)), None, Run::Set(format!("pick-effort {} {}", a.id, effort_name(e))))));
                }
            }
            if fold.is_some() {
                v.push(node(format!("{id}:start"), 2, None, MenuItem::new(t.text("menu.tree_start"), chosen, None, start)));
            }
        }
        // The rest of the catalogue, out of the way: installed, they move up.
        if !missing.is_empty() {
            v.push(node("agents-missing", 1, Some(false), MenuItem::new(t.text("menu.tree_missing"), missing.len().to_string(), None, Run::Fold)));
            for a in &missing {
                let item = MenuItem::new(a.label, format!("{} · {}", a.id, t.text("menu.agent_missing")), None, Run::Do(format!("new-session {}", a.id)));
                v.push(node(format!("agent:{}", a.id), 2, None, MenuItem { danger: true, ..item }));
            }
        }
        // Crews: start one (what it should do is asked first), or make one.
        let crews = crew::load(&l.e.ws.store);
        v.push(node("crews", 0, Some(true), MenuItem::new(t.text("menu.tree_crews"), crews.len().to_string(), None, Run::Fold)));
        for c in &crews {
            let about = self.text_n("menu.tree_crew_about", &[("leader", c.leader.agent.label().to_string()), ("n", c.members.len().to_string())]);
            v.push(node(format!("crew:{}", c.id), 1, None, MenuItem::new(c.name.clone(), about, None, Run::Type(format!("crew {} ", c.id)))));
        }
        v.push(node("crew-new", 1, Some(false), MenuItem::new(t.text("menu.tree_new_crew"), t.text("menu.tree_new_crew_about"), Some('n'), Run::Fold)));
        v.push(node("crew-new:blank", 2, None, MenuItem::new(t.text("menu.tree_blank_crew"), t.text("menu.tree_blank_crew_about"), None, Run::Do("new-crew".into()))));
        for tpl in crew::templates() {
            let c = &tpl.crew;
            let members: Vec<String> = c.members.iter().map(|s| s.role.clone()).collect();
            let about = format!("{} + {}", c.leader.agent.label(), members.join(", "));
            v.push(node(format!("crew-new:{}", tpl.id), 2, None, MenuItem::new(c.name.clone(), about, None, Run::Do(format!("new-crew {}", tpl.id)))));
        }
        v.push(node("shell", 0, None, MenuItem::new(t.text("menu.new_shell"), t.text("menu.new_shell_about"), Some('s'), Run::Command("shell".into()))));
        v.push(node("history", 0, None, MenuItem::new(t.text("menu.new_history"), t.text("menu.new_history_about"), Some('r'), Run::Command("history".into()))));
        Some((v, first))
    }

    /// `pick-model <agent> <model>`, `pick-effort <agent> <effort>`: what
    /// the agent's new sessions get; the tree stays, that branch closed.
    pub(super) fn launcher_pick(&mut self, verb: &str, arg: &str) {
        let Some((agent, value)) = arg.split_once(' ') else { return };
        let Some(kind) = AgentKind::from_id(agent) else { return };
        let Some(l) = self.live.as_mut() else { return };
        let p = l.e.config.provider(kind);
        let pick = l.picks.entry(kind).or_insert_with(|| ("default".into(), Effort::Default));
        let branch = if verb == "pick-model" {
            pick.0 = value.to_string();
            // Another model may not take the level picked: its own then.
            if !p.effort_choices(value).contains(&pick.1) {
                pick.1 = Effort::Default;
            }
            "model"
        } else {
            pick.1 = Effort::ALL.into_iter().find(|e| effort_name(*e) == value).unwrap_or_default();
            "effort"
        };
        let Some((nodes, _)) = self.launcher_nodes() else { return };
        let Some(old) = self.m.menu.take() else { return };
        let ascii = self.ascii();
        let mut mn = Menu::tree(old.title.clone(), nodes, old.at, ascii);
        mn.footer = old.footer.clone();
        mn.keep_from(&old, ascii);
        let branch = format!("agent:{agent}:{branch}");
        mn.fold_id(&branch, false, ascii);
        mn.select(&branch);
        self.m.menu = Some(mn);
    }

    /// `new-crew [template]`: the crews page, with a crew to name (or a
    /// template's copy) to set up there.
    pub(super) fn launcher_new_crew(&mut self, template: &str) {
        self.open_settings(Some("crews"));
        if template.is_empty() {
            self.crew_button("crew-new");
        } else {
            self.crew_button(&format!("crew-tpl:{template}"));
            self.settings_refresh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmo_core::providers::models::{ListedModels, ModelEntry};

    fn listed(kind: AgentKind, models: &[(&str, &[&str])]) -> ProviderSettings {
        let mut p = kind.default_settings();
        let models = models.iter().map(|(id, levels)| ModelEntry { efforts: levels.iter().map(|l| l.to_string()).collect(), ..ModelEntry::new(*id, *id) }).collect();
        p.listed = Some(ListedModels { at: 1, models, with_levels: true });
        p
    }

    #[test]
    fn each_level_says_what_the_agent_is_started_with() {
        let codex = listed(AgentKind::CODEX, &[("gpt-big", &["low", "medium", "high", "xhigh", "max"]), ("gpt-small", &["low", "medium", "high"])]);
        assert_eq!(effort_arg(&codex, "gpt-big", Effort::Max).as_deref(), Some("-c model_reasoning_effort=max"));
        // A level the model lacks is not offered, nor given.
        assert!(!codex.effort_choices("gpt-small").contains(&Effort::Max));
        assert_eq!(effort_arg(&codex, "gpt-small", Effort::Max), None);
        // No model picked: the old levels, max capped at high.
        assert_eq!(effort_arg(&codex, "default", Effort::Max).as_deref(), Some("-c model_reasoning_effort=high"));
        assert_eq!(effort_arg(&codex, "default", Effort::Default), None);

        let opencode = listed(AgentKind::from_id("opencode2").unwrap(), &[("opencode/thinker", &["low", "high", "xhigh"]), ("opencode/plain", &[])]);
        assert_eq!(effort_arg(&opencode, "opencode/thinker", Effort::Max).as_deref(), Some("opencode/thinker#xhigh"));
        assert!(opencode.effort_choices("opencode/plain").is_empty());
        assert!(opencode.effort_choices("default").is_empty());

        let claude = AgentKind::CLAUDE_CODE.default_settings();
        assert_eq!(effort_arg(&claude, "default", Effort::High).as_deref(), Some("--effort high"));
    }
}
