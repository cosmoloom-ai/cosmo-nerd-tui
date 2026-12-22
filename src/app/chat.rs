//! Keys in a session's chat: the box to write in has them, as in the
//! desktop app. Enter sends, Esc leaves the chat (its keys are Cosmo's
//! again), y / n / a number answer a card while nothing is written. The
//! quit and palette keys are Cosmo's; the tab keys and `:` too while the
//! box is empty.

use super::App;
use crate::ui::chat::Waiting;
use crate::ui::model::{Level, Menu, MenuItem, Run};
use cosmo_core::orchestrator::RunState;
use cosmo_core::providers::Effort;
use cosmo_core::session;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What a key in the chat asks for, beyond the box itself.
enum Do {
    Nothing,
    /// Not the chat's: Cosmo's key.
    Cosmo,
    Send(String),
    Answer { item: String, reply: String },
    Permission { id: String, allow: bool },
    /// Out of the chat (Esc): the keys are Cosmo's again.
    Leave,
}

impl App {
    /// A key while the chat has the keyboard. False: it is Cosmo's.
    pub(super) fn chat_key(&mut self, ev: &KeyEvent) -> bool {
        let (code, mods) = (ev.code, ev.modifiers);
        let km = &self.m.keymap;
        let Some(c) = self.m.chat.as_mut() else { return false };
        let empty = c.draft.is_empty();
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        let alt = mods.contains(KeyModifiers::ALT);
        let act = km.action("chat", code, mods);
        let waiting = if empty { c.waiting() } else { None };
        let page = c.page.get().max(4) as isize;
        // The quit key (not a letter you type) is Cosmo's: it asks first.
        // With nothing written, the tab keys and the command line are too.
        let typed = matches!(code, KeyCode::Char(_)) && !ctrl && !alt;
        let quit = !typed && km.is("quit", code, mods);
        // The `/` picker, while open, has the arrows, Tab, Enter and Esc.
        let picking = c.slash.is_some();
        let before = (c.draft.clone(), c.cur);
        let todo = if quit || (empty && (km.is("next_tab", code, mods) || km.is("prev_tab", code, mods) || km.is("command", code, mods))) {
            Do::Cosmo
        } else if picking && (act == Some("older") || act == Some("newer")) {
            c.slash_step(if act == Some("older") { -1 } else { 1 });
            Do::Nothing
        } else if picking && code == KeyCode::Tab && !ctrl && !alt {
            c.slash_pick();
            Do::Nothing
        } else if picking && act == Some("send") && !c.slash_complete() {
            // A word only begun: the picked row in its place. Written whole,
            // Enter sends it.
            c.slash_pick();
            Do::Nothing
        } else if picking && km.is("leave", code, mods) {
            c.slash = None;
            Do::Nothing
        } else if act == Some("newline") {
            c.insert("\n");
            Do::Nothing
        } else if act == Some("send") {
            match c.waiting() {
                _ if c.draft.trim().is_empty() => Do::Nothing,
                // A question waiting: what is written answers it.
                Some(Waiting::Choice { item, .. }) => Do::Answer { item, reply: c.take().trim().to_string() },
                _ => Do::Send(c.take()),
            }
        } else if km.is("leave", code, mods) {
            Do::Leave
        } else if act == Some("scroll_up") || act == Some("scroll_down") {
            c.scroll_by(if act == Some("scroll_up") { page / 2 } else { -page / 2 });
            Do::Nothing
        } else if act == Some("allow") && matches!(waiting, Some(Waiting::Permission { .. } | Waiting::Approval { .. })) {
            answer(waiting.unwrap(), true)
        } else if act == Some("deny") && matches!(waiting, Some(Waiting::Permission { .. } | Waiting::Approval { .. })) {
            answer(waiting.unwrap(), false)
        } else if let (Some(Waiting::Choice { item, options }), KeyCode::Char(d @ '1'..='9')) = (&waiting, code)
            && let Some(o) = options.get(d as usize - '1' as usize)
            && !ctrl
            && !alt
        {
            Do::Answer { item: item.clone(), reply: o.clone() }
        } else if act == Some("older") || act == Some("newer") {
            let older = act == Some("older");
            if c.recall.is_some() || empty {
                recall(c, older);
            } else {
                c.vertical(older);
            }
            Do::Nothing
        } else {
            match code {
                KeyCode::Char('a') if ctrl => {
                    c.home(false);
                    Do::Nothing
                }
                KeyCode::Char('e') if ctrl => {
                    c.home(true);
                    Do::Nothing
                }
                KeyCode::Char('w') if ctrl => {
                    c.delete_word();
                    Do::Nothing
                }
                KeyCode::Char('u') if ctrl => {
                    c.delete_line();
                    Do::Nothing
                }
                KeyCode::Backspace if alt || ctrl => {
                    c.delete_word();
                    Do::Nothing
                }
                KeyCode::Char(ch) if !ctrl && !alt => {
                    c.insert(&ch.to_string());
                    Do::Nothing
                }
                KeyCode::Backspace => {
                    c.backspace();
                    Do::Nothing
                }
                KeyCode::Delete => {
                    c.delete();
                    Do::Nothing
                }
                KeyCode::Left => {
                    c.left();
                    Do::Nothing
                }
                KeyCode::Right => {
                    c.right();
                    Do::Nothing
                }
                KeyCode::Home => {
                    c.home(false);
                    Do::Nothing
                }
                KeyCode::End => {
                    c.home(true);
                    Do::Nothing
                }
                KeyCode::Tab => {
                    c.insert("    ");
                    Do::Nothing
                }
                _ => Do::Nothing,
            }
        };
        let run = c.run.clone();
        if !matches!(todo, Do::Nothing | Do::Cosmo) {
            c.scroll = 0;
            c.recall = None;
        }
        if (c.draft.as_str(), c.cur) != (before.0.as_str(), before.1) {
            c.update_slash();
        }
        if matches!(todo, Do::Leave) {
            self.m.leave();
            return true;
        }
        // The chat's own commands and `/model` are Cosmo's to do.
        if let Do::Send(text) = &todo
            && self.chat_command(&run, text)
        {
            return true;
        }
        let Some(l) = self.live.as_mut() else { return !matches!(todo, Do::Cosmo) };
        let orch = &mut l.e.orch;
        // A command of the agent's own (`/status`, `/config`, `/clear` …)
        // sent while it waits for you: it may answer on its own screen, in a
        // panel that takes every key until closed (what is written in the
        // chat meanwhile would go into it), so its terminal comes forward
        // until it is back at its prompt.
        let own_screen = match &todo {
            Do::Send(text) if text.trim_start().starts_with('/') => {
                let busy = orch.runs().iter().any(|r| r.id == run && matches!(r.state, RunState::Working | RunState::Waiting | RunState::WaitingOnAgent));
                (!busy && orch.has_terminal(&run)).then(|| text.split_whitespace().next().unwrap_or_default().to_string())
            }
            _ => None,
        };
        let done = match todo {
            Do::Cosmo => return false,
            Do::Nothing | Do::Leave => Ok(()),
            Do::Send(text) => orch.send_from_chat(&run, &text, false),
            Do::Answer { item, reply } => orch.answer(&item, &reply),
            Do::Permission { id, allow } => orch.answer_permission(&run, &id, allow),
        };
        if let Err(e) = done {
            let say = self.t.text_with("chat.sent_failed", &|k| (k == "error").then(|| e.to_string()));
            self.m.say(Level::Warn, say);
        } else if let Some(cmd) = own_screen {
            let seen = l.e.orch.chat(&run).map_or(0, |v| v.entries.len());
            self.m.views.insert(run.clone(), false);
            self.m.peek = Some(crate::ui::model::Peek { run, seen, at: std::time::Instant::now(), left_prompt: false });
            let agent = self.m.chat.as_ref().map(|c| c.agent.clone()).unwrap_or_default();
            let back = self.m.keymap.prefix.label();
            let said = self.t.text_with("chat.own_screen", &|k| match k {
                "agent" => Some(agent.clone()),
                "command" => Some(cmd.clone()),
                "back" => Some(back.clone()),
                _ => None,
            });
            self.m.say(Level::Info, said);
        }
        true
    }

    /// Pasted into the chat: into the box, lines kept.
    pub(super) fn chat_paste(&mut self, text: &str) {
        if let Some(c) = self.m.chat.as_mut() {
            c.insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
            c.update_slash();
        }
    }

    /// A message that is a command of the chat itself, done here as the
    /// desktop app does: `/fork`, `/btw` and `/side` (a fork), `/exit` (the
    /// agent stops), `/model` (its models to pick from; `/model NAME`
    /// switches). True when it was one; anything else goes to the agent.
    fn chat_command(&mut self, run: &str, text: &str) -> bool {
        use cosmo_core::session::fork::{self, ForkCommand};
        let Some(l) = self.live.as_mut() else { return false };
        let t = &self.t;
        let agent = self.m.chat.as_ref().map(|c| c.agent.clone()).unwrap_or_default();
        match fork::parse_command(text) {
            Some(ForkCommand::Fork) | Some(ForkCommand::Side(_)) => {
                let question = match fork::parse_command(text) {
                    Some(ForkCommand::Side(q)) => Some(q),
                    _ => None,
                };
                match l.e.orch.fork(run, None, question.as_deref()) {
                    Ok(new) => {
                        let said = t.text(if question.is_some() { "chat.side_started" } else { "chat.forked" });
                        self.show_session(new);
                        self.m.say(Level::Ok, said);
                    }
                    Err(e) => self.m.say(Level::Warn, format!("{e:#}")),
                }
                return true;
            }
            Some(ForkCommand::Exit) => {
                l.e.stop(run);
                let said = t.text_with("chat.exited", &|k| (k == "agent").then(|| agent.clone()));
                self.m.say(Level::Ok, said);
                return true;
            }
            None => {}
        }
        let line = text.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if word == "/effort" {
            return self.effort_command(run, rest.trim());
        }
        if word != "/model" {
            return false;
        }
        let rest = rest.trim();
        if !rest.is_empty() {
            self.set_model(run, rest);
            return true;
        }
        let Some(kind) = self.m.chat.as_ref().and_then(|c| c.kind) else { return false };
        let choices = l.e.config.provider(kind).model_choices();
        if choices.is_empty() {
            // No list of its own: the agent's picker, on its screen.
            return false;
        }
        let now = self.m.chat.as_ref().map(|c| c.model.clone()).unwrap_or_default();
        let mark = |id: &str| if id == now || (now.is_empty() && id == "default") { format!(" · {}", t.text("chat.model_now")) } else { String::new() };
        let mut items = vec![MenuItem::new("default", format!("{}{}", t.text("chat.model_default"), mark("default")), None, Run::Do(format!("set-model {run} default")))];
        for m in choices {
            items.push(MenuItem::new(m.label.clone(), format!("{}{}", m.id, mark(&m.id)), None, Run::Do(format!("set-model {run} {}", m.id))));
        }
        let sel = items.iter().position(|i| i.detail.ends_with(&format!(" · {}", t.text("chat.model_now")))).unwrap_or(0);
        let title = t.text_with("chat.models", &|k| (k == "agent").then(|| agent.clone()));
        self.m.menu = Some(Menu { sel, ..Menu::new(title, items, None) });
        true
    }

    /// `/effort`: the levels the session's model takes to pick from;
    /// `/effort LEVEL` switches. Without levels (the model has none) it
    /// says so.
    fn effort_command(&mut self, run: &str, level: &str) -> bool {
        let t = &self.t;
        let Some(c) = self.m.chat.as_ref() else { return false };
        let (now, choices, agent) = (c.effort, c.efforts.clone(), c.agent.clone());
        let model = if c.model_label.is_empty() { t.text("chat.model_default_short") } else { c.model_label.clone() };
        if choices.is_empty() {
            let said = t.text_with("chat.effort_none", &|k| (k == "model").then(|| model.clone()));
            self.m.say(Level::Info, said);
            return true;
        }
        if !level.is_empty() {
            match choices.iter().find(|e| effort_word(**e) == level.to_lowercase()) {
                Some(e) => self.set_effort(run, *e),
                None => {
                    let all: Vec<String> = choices.iter().map(|e| effort_word(*e)).collect();
                    self.m.say(Level::Warn, t.text_with("chat.effort_unknown", &|k| match k {
                        "level" => Some(level.to_string()),
                        "levels" => Some(all.join(", ")),
                        _ => None,
                    }));
                }
            }
            return true;
        }
        let items: Vec<MenuItem> = choices
            .iter()
            .map(|e| {
                let about = if *e == Effort::Default { t.text("chat.effort_default") } else { String::new() };
                let mark = if *e == now { format!(" · {}", t.text("chat.model_now")) } else { String::new() };
                MenuItem::new(effort_word(*e), format!("{about}{mark}"), None, Run::Do(format!("set-effort {run} {}", effort_word(*e))))
            })
            .collect();
        let sel = choices.iter().position(|e| *e == now).unwrap_or(0);
        let title = t.text_with("chat.efforts", &|k| match k {
            "agent" => Some(agent.clone()),
            "model" => Some(model.clone()),
            _ => None,
        });
        self.m.menu = Some(Menu { sel, ..Menu::new(title, items, None) });
        true
    }

    /// The session's effort, now if its agent can switch while it runs
    /// (Claude Code's `/effort`, Codex's keys), else from its next start.
    pub(super) fn set_effort(&mut self, run: &str, effort: Effort) {
        let Some(l) = self.live.as_mut() else { return };
        let word = effort_word(effort);
        let said = match l.e.orch.set_effort(run, effort) {
            Ok(cosmo_core::orchestrator::Applied::Live) => self.t.text_with("chat.effort_live", &|k| (k == "effort").then(|| word.clone())),
            Ok(_) => self.t.text_with("chat.effort_resume", &|k| (k == "effort").then(|| word.clone())),
            Err(e) => return self.m.say(Level::Warn, format!("{e:#}")),
        };
        self.m.say(Level::Ok, said);
    }

    /// `/model` or `/effort` as if written in the chat (a click on the
    /// model or effort over the box).
    pub(super) fn chat_pick(&mut self, what: &str) {
        let Some(run) = self.m.chat.as_ref().map(|c| c.run.clone()) else { return };
        self.chat_command(&run, what);
    }

    /// The session's model, now if its agent can switch while it runs,
    /// else from its next start.
    pub(super) fn set_model(&mut self, run: &str, model: &str) {
        let Some(l) = self.live.as_mut() else { return };
        let said = match l.e.orch.set_model(run, model) {
            Ok(cosmo_core::orchestrator::Applied::Live) => self.t.text_with("chat.model_live", &|k| (k == "model").then(|| model.to_string())),
            Ok(_) => self.t.text_with("chat.model_resume", &|k| (k == "model").then(|| model.to_string())),
            Err(e) => return self.m.say(Level::Warn, format!("{e:#}")),
        };
        self.m.say(Level::Ok, said);
    }
}

/// The card waiting, answered yes or no.
fn answer(w: Waiting, yes: bool) -> Do {
    match w {
        Waiting::Permission { id } => Do::Permission { id, allow: yes },
        Waiting::Approval { item } => Do::Answer { item, reply: if yes { session::APPROVE } else { session::DENY }.to_string() },
        Waiting::Choice { .. } => Do::Nothing,
    }
}

/// Up: a message sent before into the box; Down: a later one, then empty.
fn recall(c: &mut crate::ui::chat::Chat, older: bool) {
    let mut sent: Vec<String> = c
        .view
        .as_ref()
        .map(|v| v.entries.iter().filter_map(|e| if let session::ChatItem::UserMessage { text } = &e.item { Some(text.clone()) } else { None }).collect())
        .unwrap_or_default();
    sent.dedup();
    if sent.is_empty() {
        return;
    }
    let next = match (c.recall, older) {
        (None, true) => Some(0),
        (None, false) => None,
        (Some(i), true) => Some((i + 1).min(sent.len() - 1)),
        (Some(0), false) => None,
        (Some(i), false) => Some(i - 1),
    };
    c.recall = next;
    match next {
        Some(i) => c.set_draft(sent[sent.len() - 1 - i].clone()),
        None => {
            c.take();
        }
    }
}

/// An effort level as it is written (`/effort high`).
pub(super) fn effort_word(e: Effort) -> String {
    format!("{e:?}").to_lowercase()
}
