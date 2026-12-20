//! Answers the `cosmo` command's calls to the running app (its control
//! socket): the workspace and its agents, opening files, notifications.
//! Tabs, panes and layouts are the desktop app's: those calls say so.

use super::App;
use crate::ui::model::{Level, Tab};
use cosmo_core::control::{ErrorBody, Request, Response, Server, param_str};
use cosmo_core::orchestrator::RunInfo;
use serde_json::{Value, json};
use std::path::PathBuf;

fn fail(code: &str, message: impl Into<String>) -> ErrorBody {
    ErrorBody { code: code.into(), message: message.into() }
}

/// An agent as the `cosmo` command reads it; `n` its number in the
/// workspace (oldest first: ws1.agent1).
fn run_json(r: &RunInfo, n: usize) -> Value {
    let starting = r.starting || r.state == cosmo_core::orchestrator::RunState::Queued;
    json!({
        "handle": format!("ws1.agent{n}"),
        "workspace": "ws1",
        "kind": r.agent.id(),
        "kind_label": r.agent.label(),
        "starting": starting,
        "ready": !starting && r.state.is_live(),
        "id": r.id,
        "title": r.title,
        "agent": r.agent.id(),
        "agent_name": r.agent.label(),
        "state": format!("{:?}", r.state).to_lowercase(),
        "status": cosmo_core::pane_api::status(r.state, r.unseen),
        "live": r.state.is_live(),
        "needs_you": r.state.needs_you(),
        "unseen": r.unseen,
        "role": r.role,
        "model": r.model,
        "branch": r.branch,
        "cwd": r.cwd,
        "task": r.task_id,
        "crew": r.crew_id,
        "parent": r.parent,
        "started": r.started,
        "last_line": r.last_line,
    })
}

/// Starts listening; `None` (and a line in Cosmo's log) when it cannot.
pub fn start() -> Option<Server> {
    Server::start().map_err(|e| cosmo_core::store::log_warn(&format!("cosmo CLI requests: {e:#}"))).ok()
}

/// Every session with its number (newest first, as the list shows them).
fn records(runs: &[RunInfo]) -> Vec<Value> {
    let n = runs.len();
    runs.iter().enumerate().map(|(i, r)| run_json(r, n - i)).collect()
}

impl App {
    /// The calls waiting, answered.
    pub(super) fn control(&mut self) {
        let Some(l) = self.live.as_mut() else { return };
        let Some(server) = l.control.as_mut() else { return };
        let root = l.e.root().to_path_buf();
        server.announce(std::slice::from_ref(&root), Some(&root));
        let requests = server.take();
        for req in requests {
            let resp = match self.answer_call(&req) {
                Ok(v) => Response::ok(&req.id, v),
                Err(e) => Response { id: req.id.clone(), result: None, error: Some(e) },
            };
            if let Some(server) = self.live.as_ref().and_then(|l| l.control.as_ref()) {
                server.respond(&resp);
            }
        }
    }

    /// The session a call names: by id, title, or the `ws1.agentN` handle.
    fn named_run(&self, p: &Value) -> Result<RunInfo, ErrorBody> {
        let l = self.live.as_ref().ok_or_else(|| fail("no_workspace", "no workspace is open"))?;
        let named = p.get("agent").or_else(|| p.get("id")).and_then(Value::as_str).ok_or_else(|| fail("invalid_params", "`agent` is required"))?;
        let runs = l.e.runs();
        let by_handle = named.strip_prefix("ws1.agent").and_then(|n| n.parse::<usize>().ok()).and_then(|n| runs.len().checked_sub(n)).and_then(|i| runs.get(i));
        runs.iter()
            .find(|r| r.id == named || r.title == named)
            .or(by_handle)
            .cloned()
            .ok_or_else(|| fail("not_found", format!("no agent {named}")))
    }

    fn answer_call(&mut self, req: &Request) -> Result<Value, ErrorBody> {
        let p = &req.params;
        let l = self.live.as_mut().ok_or_else(|| fail("no_workspace", "no workspace is open"))?;
        let root = l.e.root().to_path_buf();
        match req.method.as_str() {
            "app.ping" => Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "pid": std::process::id(), "protocol": 2, "app": "cosmo-nerd-tui" })),
            "app.status" => {
                let runs = l.e.runs();
                let mut counts = std::collections::BTreeMap::<&str, usize>::new();
                for r in runs.iter().filter(|r| r.state.is_live()) {
                    *counts.entry(cosmo_core::pane_api::status(r.state, r.unseen)).or_default() += 1;
                }
                let inbox = cosmo_core::inbox::open_count(&l.e.ws.store);
                let shown = l.selected(&self.m);
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "app": "cosmo-nerd-tui",
                    "pid": std::process::id(),
                    "window_active": true,
                    "place": format!("{:?}", self.m.tab).to_lowercase(),
                    "workspace": { "handle": "ws1", "root": root },
                    "terminal": null,
                    "agent": shown,
                    "workspaces": 1,
                    "agents": counts,
                    "inbox": inbox,
                    "socket": cosmo_core::control::socket_path(),
                }))
            }
            "workspace.list" | "app.tree" | "app.snapshot" | "workspace.get" | "workspace.show" => {
                let runs = l.e.runs();
                let live = runs.iter().filter(|r| r.state.is_live()).count();
                let mut w = json!({
                    "handle": "ws1",
                    "root": root,
                    "name": l.e.name(),
                    "number": 1,
                    "active": true,
                    "git": cosmo_core::git::may_read(&root),
                    "counts": { "terminals": 0, "tabs": 0, "agents": live },
                });
                match req.method.as_str() {
                    "workspace.list" => Ok(json!({ "workspaces": [w] })),
                    "workspace.get" | "workspace.show" => Ok(w),
                    _ => {
                        w["tabs"] = json!([]);
                        w["agents"] = Value::Array(records(&runs));
                        Ok(json!({ "workspaces": [w] }))
                    }
                }
            }
            "automation.run" => {
                let id = p.get("id").and_then(Value::as_str).ok_or_else(|| fail("invalid_params", "`id` is required"))?;
                let rerun = p.get("rerun").and_then(Value::as_str);
                let run = crate::automate::run_now(&mut l.e, &self.t, id, rerun).map_err(|e| fail("failed", e))?;
                Ok(serde_json::to_value(&run).unwrap_or_default())
            }
            "agent.list" => Ok(json!({ "agents": records(&l.e.runs()) })),
            "agent.show" | "agent.get" => {
                let r = self.named_run(p)?;
                let runs = self.live.as_ref().map(|l| l.e.runs()).unwrap_or_default();
                Ok(records(&runs).into_iter().find(|v| v["id"] == r.id.as_str()).unwrap_or_default())
            }
            "agent.read" => {
                let r = self.named_run(p)?;
                let l = self.live.as_ref().ok_or_else(|| fail("no_workspace", "no workspace is open"))?;
                let limit = p.get("lines").or_else(|| p.get("limit")).and_then(Value::as_u64).map(|n| n as u32);
                let got = match l.e.orch.terminal(&r.id) {
                    Some(ts) => ts.with(|vt| cosmo_core::pane_api::read(vt, cosmo_core::pane_api::ReadSource::RecentUnwrapped, limit, false)),
                    None => None,
                };
                let got = got.unwrap_or_else(|| cosmo_core::pane_api::last_lines(&l.e.orch.log(&r.id).join("\n"), limit));
                let lines: Vec<&str> = got.text.lines().collect();
                Ok(json!({ "text": got.text, "lines": lines, "truncated": got.truncated }))
            }
            "agent.send" | "agent.prompt" => {
                let r = self.named_run(p)?;
                let text = param_str(p, "text")?.to_string();
                let l = self.live.as_mut().ok_or_else(|| fail("no_workspace", "no workspace is open"))?;
                l.e.orch.send_to_session(&r.id, &text).map_err(|e| fail("failed", format!("{e:#}")))?;
                Ok(json!({ "id": r.id, "title": r.title }))
            }
            "agent.input" => {
                let r = self.named_run(p)?;
                let keys = cosmo_core::pane_api::parse_keys(&cosmo_core::pane_api::keys_param(&p["keys"]))?;
                let l = self.live.as_ref().ok_or_else(|| fail("no_workspace", "no workspace is open"))?;
                let ts = l.e.orch.terminal(&r.id).ok_or_else(|| fail("agent_not_running", "the agent is not running"))?;
                let bytes = ts.with(|vt| cosmo_core::pane_api::encode_keys(vt, &keys)).unwrap_or_default();
                ts.input(&bytes);
                Ok(json!({}))
            }
            "agent.focus" => {
                let r = self.named_run(p)?;
                if let Some(i) = self.live.as_ref().and_then(|l| l.ids.iter().position(|id| *id == r.id)) {
                    self.m.selected = i;
                    self.m.sel_worktree = None;
                    self.m.set_tab(Tab::Sessions);
                }
                Ok(json!({}))
            }
            "file.open" => {
                let path = PathBuf::from(param_str(p, "path")?);
                if !path.exists() {
                    return Err(fail("not_found", format!("{} does not exist", path.display())));
                }
                let line = p.get("line").and_then(Value::as_u64).map(|l| l as u32);
                self.open_in_editor(&path, line);
                Ok(json!({}))
            }
            "notification.show" => {
                let title = param_str(p, "title")?.to_string();
                let text = match p.get("body").and_then(Value::as_str) {
                    Some(b) => format!("{title}: {b}"),
                    None => title,
                };
                self.m.notices.insert(0, (Level::Info, text.clone()));
                self.m.notices.truncate(30);
                self.m.say(Level::Info, text);
                if p.get("sound").and_then(Value::as_str).is_some_and(|s| s != "none") {
                    // The terminal's bell.
                    print!("\x07");
                }
                Ok(json!({}))
            }
            "window.title" => {
                let title = p.get("title").and_then(Value::as_str).unwrap_or("cosmo");
                print!("\x1b]2;{}\x07", title.replace(['\x07', '\x1b'], ""));
                Ok(json!({}))
            }
            "config.reload" => {
                l.reload_config_now(&mut self.m);
                Ok(json!({ "warnings": [] }))
            }
            "ports.list" => {
                let list = cosmo_core::ports::listeners();
                let all = p.get("all").and_then(Value::as_bool) == Some(true);
                let v = if all { serde_json::to_value(list) } else { serde_json::to_value(cosmo_core::ports::attribute(list, &l.wt_paths)) };
                Ok(v.unwrap_or_default())
            }
            other if cosmo_core::control::known(other) => Err(fail("failed", format!("{other}: tabs, panes and layouts are the desktop app's; cosmo-nerd-tui answers the app, workspace, agent, file, notification, window, config and ports calls"))),
            other => Err(fail("unknown_method", format!("unknown method `{other}`"))),
        }
    }
}
