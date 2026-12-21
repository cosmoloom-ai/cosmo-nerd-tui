//! Keys in a session's chat: the box to write in has them, as in the
//! desktop app. Enter sends, Esc stops the agent's turn, y / n / a number
//! answer a card while nothing is written. Cosmo's own keys come after
//! the prefix; the tab keys and `:` work while the box is empty.

use super::App;
use crate::ui::chat::Waiting;
use crate::ui::model::Level;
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
    Interrupt,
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
        // With nothing written, the tab keys and the command line are Cosmo's.
        let todo = if empty && (km.is("next_tab", code, mods) || km.is("prev_tab", code, mods) || km.is("command", code, mods)) {
            Do::Cosmo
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
        } else if act == Some("interrupt") {
            if c.working() { Do::Interrupt } else { Do::Nothing }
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
                KeyCode::Char('c') if ctrl => {
                    // Clears what is written; with nothing written, stops the turn.
                    if !empty {
                        c.take();
                        c.recall = None;
                        Do::Nothing
                    } else if c.working() {
                        Do::Interrupt
                    } else {
                        Do::Nothing
                    }
                }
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
        let Some(l) = self.live.as_mut() else { return !matches!(todo, Do::Cosmo) };
        let orch = &mut l.e.orch;
        let done = match todo {
            Do::Cosmo => return false,
            Do::Nothing => Ok(()),
            Do::Send(text) => orch.send_from_chat(&run, &text, false),
            Do::Answer { item, reply } => orch.answer(&item, &reply),
            Do::Permission { id, allow } => orch.answer_permission(&run, &id, allow),
            Do::Interrupt => {
                orch.input(&run, b"\x1b");
                Ok(())
            }
        };
        if let Err(e) = done {
            let say = self.t.text_with("chat.sent_failed", &|k| (k == "error").then(|| e.to_string()));
            self.m.say(Level::Warn, say);
        }
        true
    }

    /// Pasted into the chat: into the box, lines kept.
    pub(super) fn chat_paste(&mut self, text: &str) {
        if let Some(c) = self.m.chat.as_mut() {
            c.insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
        }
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
