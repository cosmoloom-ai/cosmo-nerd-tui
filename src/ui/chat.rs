//! A session as a chat, the way the desktop app shows it: what you sent,
//! what the agent said, its tool calls folded into steps, what it waits on
//! as cards, and a box to write in. It is drawn from Cosmo's own record of
//! the session (`cosmo_core::session`), not from the agent's terminal; the
//! terminal stays one key away.

use super::mouse::Act;
use super::widgets::{fg, fill, on};
use crate::theme::Theme;
use cosmo_core::orchestrator::RunState;
use cosmo_core::orchestrator::ChatView;
use cosmo_core::session::composer::{self, SlashItem, SlashKind};
use cosmo_core::session::{ChatEntry, ChatItem, DiffLineKind, PermissionState, StepStatus, ToolStatus};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Widget;
use std::cell::{Cell, RefCell};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Tool calls in a row, from this many on, fold into one line of steps.
const STEP_RUN: usize = 3;
/// Lines of a change shown before "n more".
const DIFF_LINES: usize = 10;
/// Lines of a long message of yours shown before "n more".
const USER_LINES: usize = 12;
/// The most lines the box to write in grows to.
const DRAFT_LINES: usize = 6;

/// The open session's chat and the message being written.
#[derive(Default)]
pub struct Chat {
    pub run: String,
    /// The agent's name, for "Message Claude Code".
    pub agent: String,
    /// Which agent, and where it works: its `/` commands and skills.
    pub kind: Option<cosmo_core::providers::AgentKind>,
    pub cwd: std::path::PathBuf,
    /// The model it runs, for the `/model` list, and its name.
    pub model: String,
    pub model_label: String,
    /// Its reasoning effort, and the levels its model takes (none: the
    /// model has no levels to pick, no `/effort`).
    pub effort: cosmo_core::providers::Effort,
    pub efforts: Vec<cosmo_core::providers::Effort>,
    /// The `/` picker while a `/word` is being written: the rows shown and
    /// the one picked.
    pub slash: Option<(Vec<SlashItem>, usize)>,
    /// Every `/` row of this agent, read once.
    pub slash_all: Option<Vec<SlashItem>>,
    pub view: Option<ChatView>,
    pub state: RunState,
    pub started: i64,
    pub last_line: String,
    pub starting: bool,
    /// The message being written, and the cursor in it (in characters).
    pub draft: String,
    pub cur: usize,
    /// Lines scrolled back from the newest.
    pub scroll: usize,
    /// Which message sent before is in the box (Up, Down), newest 0.
    pub recall: Option<usize>,
    /// How far back it can scroll, and the lines in sight (known once drawn).
    pub most: Cell<usize>,
    pub page: Cell<usize>,
    /// The record's lines, and what they were made for.
    cache: RefCell<Option<(String, Vec<Line<'static>>)>>,
}

/// What a card waits for, the oldest first.
#[derive(Clone, Debug, PartialEq)]
pub enum Waiting {
    /// Allow once or deny (a tool the agent wants to use).
    Permission { id: String },
    /// Approve or deny (an approval asked through Cosmo).
    Approval { item: String },
    /// One of these, or any answer typed.
    Choice { item: String, options: Vec<String> },
}

impl Chat {
    pub fn new(run: &str) -> Chat {
        Chat { run: run.to_string(), ..Default::default() }
    }

    /// The new record, when it changed (the drawing is made again).
    pub fn set_view(&mut self, view: Option<ChatView>) {
        if self.view.as_ref().map(|v| v.revision) != view.as_ref().map(|v| v.revision) {
            self.view = view;
        }
    }

    pub fn working(&self) -> bool {
        matches!(self.state, RunState::Working)
    }

    /// The oldest card still waiting for an answer.
    pub fn waiting(&self) -> Option<Waiting> {
        let v = self.view.as_ref()?;
        v.entries.iter().find_map(|e| match &e.item {
            ChatItem::PermissionRequest { id, state: PermissionState::Pending, .. } => Some(Waiting::Permission { id: id.clone() }),
            ChatItem::Ask { item, approval: true, state: PermissionState::Pending, .. } => Some(Waiting::Approval { item: item.clone() }),
            ChatItem::Ask { item, options, state: PermissionState::Pending, .. } => Some(Waiting::Choice { item: item.clone(), options: options.clone() }),
            _ => None,
        })
    }

    // ---- the `/` picker ------------------------------------------------------------

    /// The `/word` the cursor is in (at the start or after a space).
    pub fn slash_token(&self) -> Option<composer::Token> {
        composer::token_at(&self.draft, self.at(), '/')
    }

    /// The picker for what is written now: the agent's commands and skills
    /// that match the `/word` at the cursor, or none.
    pub fn update_slash(&mut self) {
        let Some(tok) = self.slash_token() else {
            self.slash = None;
            return;
        };
        if self.slash_all.is_none() {
            let mut rows = match self.kind {
                Some(k) => composer::slash_items(k, &composer::Places::user(&self.cwd)),
                None => vec![],
            };
            // Cosmo's own, as `/model`: the session's reasoning effort.
            if self.kind.is_some() {
                rows.retain(|r| r.name != "effort");
                rows.push(SlashItem { name: "effort".into(), description: "Choose the reasoning effort".into(), hint: "[level]".into(), kind: SlashKind::Command, insert: "/effort".into() });
            }
            self.slash_all = Some(rows);
        }
        let mut rows = composer::filter_slash(self.slash_all.as_deref().unwrap_or_default(), &tok.query, 50);
        // `/effort` while the model has levels to pick.
        rows.retain(|r| r.name != "effort" || !self.efforts.is_empty());
        if rows.is_empty() {
            self.slash = None;
            return;
        }
        let sel = self.slash.as_ref().map_or(0, |(_, s)| *s).min(rows.len() - 1);
        self.slash = Some((rows, sel));
    }

    /// Up / Down in the picker.
    pub fn slash_step(&mut self, by: isize) {
        if let Some((rows, sel)) = self.slash.as_mut() {
            *sel = (*sel as isize + by).rem_euclid(rows.len().max(1) as isize) as usize;
        }
    }

    /// The picked row in place of the `/word` (and a space after it).
    pub fn slash_pick(&mut self) {
        let (Some(tok), Some((rows, sel))) = (self.slash_token(), self.slash.take()) else { return };
        let Some(row) = rows.get(sel) else { return };
        let (text, at) = composer::replace_token(&self.draft, &tok, self.at(), &row.insert);
        self.cur = text[..at].chars().count();
        self.draft = text;
    }

    /// The `/word` written is the picked row's whole name.
    pub fn slash_complete(&self) -> bool {
        let (Some(tok), Some((rows, sel))) = (self.slash_token(), self.slash.as_ref()) else { return false };
        rows.get(*sel).is_some_and(|r| r.name == tok.query)
    }

    // ---- the message being written ------------------------------------------------

    fn at(&self) -> usize {
        self.draft.char_indices().nth(self.cur).map_or(self.draft.len(), |(i, _)| i)
    }

    pub fn insert(&mut self, s: &str) {
        let at = self.at();
        self.draft.insert_str(at, s);
        self.cur += s.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cur > 0 {
            self.cur -= 1;
            let at = self.at();
            self.draft.remove(at);
        }
    }

    pub fn delete(&mut self) {
        if self.cur < self.draft.chars().count() {
            let at = self.at();
            self.draft.remove(at);
        }
    }

    pub fn left(&mut self) {
        self.cur = self.cur.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cur = (self.cur + 1).min(self.draft.chars().count());
    }

    /// To the start or the end of the line the cursor is on.
    pub fn home(&mut self, end: bool) {
        let chars: Vec<char> = self.draft.chars().collect();
        if end {
            while self.cur < chars.len() && chars[self.cur] != '\n' {
                self.cur += 1;
            }
        } else {
            while self.cur > 0 && chars[self.cur - 1] != '\n' {
                self.cur -= 1;
            }
        }
    }

    /// To the line above or below, at the same column when it is that long.
    pub fn vertical(&mut self, up: bool) {
        let chars: Vec<char> = self.draft.chars().collect();
        let start = |mut i: usize| {
            while i > 0 && chars[i - 1] != '\n' {
                i -= 1;
            }
            i
        };
        let here = start(self.cur);
        let col = self.cur - here;
        let target = if up {
            if here == 0 {
                return;
            }
            start(here - 1)
        } else {
            match chars[self.cur..].iter().position(|c| *c == '\n') {
                Some(n) => self.cur + n + 1,
                None => return,
            }
        };
        let len = chars[target..].iter().position(|c| *c == '\n').unwrap_or(chars.len() - target);
        self.cur = target + col.min(len);
    }

    /// The word before the cursor goes (ctrl+w).
    pub fn delete_word(&mut self) {
        let chars: Vec<char> = self.draft.chars().collect();
        let mut from = self.cur;
        while from > 0 && chars[from - 1] == ' ' {
            from -= 1;
        }
        while from > 0 && !chars[from - 1].is_whitespace() {
            from -= 1;
        }
        let (a, b) = (self.byte(from), self.at());
        self.draft.replace_range(a..b, "");
        self.cur = from;
    }

    /// The line before the cursor goes (ctrl+u).
    pub fn delete_line(&mut self) {
        let end = self.cur;
        self.home(false);
        let (a, b) = (self.at(), self.byte(end));
        self.draft.replace_range(a..b, "");
    }

    fn byte(&self, chars: usize) -> usize {
        self.draft.char_indices().nth(chars).map_or(self.draft.len(), |(i, _)| i)
    }

    /// The message, taken out of the box.
    pub fn take(&mut self) -> String {
        self.cur = 0;
        self.slash = None;
        std::mem::take(&mut self.draft)
    }

    pub fn set_draft(&mut self, text: String) {
        self.cur = text.chars().count();
        self.draft = text;
    }

    pub fn scroll_by(&mut self, lines: isize) {
        let most = self.most.get();
        self.scroll = (self.scroll as isize + lines).clamp(0, most as isize) as usize;
    }
}

/// The words of the chat, from the theme.
pub struct Words<'a> {
    pub t: &'a Theme,
    /// The keys that answer a card: (allow, deny).
    pub answer: (String, String),
    /// The keys that stop the agent's turn: (out of the chat, then stop).
    pub stop: (String, String),
}

impl Words<'_> {
    fn text(&self, key: &str) -> String {
        self.t.text(&format!("chat.{key}"))
    }

    fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.t.text_with(&format!("chat.{key}"), &|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()))
    }
}

/// The chat in `area`: the conversation, what the agent is doing now,
/// and the box to write in at the bottom.
#[allow(clippy::too_many_arguments)]
pub fn draw(w: &Words, c: &Chat, area: Rect, buf: &mut Buffer, hits: &super::mouse::Hits, cursor: &Cell<Option<(u16, u16)>>, focused: bool, secs: f64) {
    let t = w.t;
    fill(buf, area, t, "bg");
    if area.width < 16 || area.height < 4 {
        return;
    }
    hits.add(area, Act::Chat);
    let inner = Rect { x: area.x + 1, width: area.width - 2, ..area };

    // The box to write in.
    let rows = draft_rows(&c.draft, inner.width.saturating_sub(2) as usize);
    let box_h = (rows.len().clamp(1, DRAFT_LINES) + 1) as u16;
    let box_area = Rect { y: area.bottom() - box_h, height: box_h, ..inner };
    composer(w, c, box_area, buf, cursor, focused, &rows);
    choices(w, c, box_area, buf, hits);

    // The conversation, newest at the bottom.
    let talk = Rect { height: area.height - box_h, ..inner };
    // Only the lines in sight are drawn; the record is made once a change.
    refresh(w, c, talk.width);
    let cache = c.cache.borrow();
    let rec: &[Line] = cache.as_ref().map_or(&[], |(_, l)| l.as_slice());
    let now = tail(w, c, talk.width as usize, secs, focused);
    let total = rec.len() + now.len();
    let h = talk.height as usize;
    c.most.set(total.saturating_sub(h));
    c.page.set(h);
    let scroll = c.scroll.min(c.most.get());
    let start = total.saturating_sub(h + scroll);
    // Short: it sits at the bottom, over the box, like a chat.
    let y0 = talk.y + (h.saturating_sub(total - start)) as u16;
    for (i, at) in (start..total - scroll).enumerate() {
        let line = if at < rec.len() { &rec[at] } else { &now[at - rec.len()] };
        buf.set_line(talk.x, y0 + i as u16, line, talk.width);
    }
    if total == 0 {
        let note = w.with("empty", &[("agent", c.agent.clone())]);
        let r = Rect { y: talk.y + talk.height / 2, height: 1, ..talk };
        Line::from(Span::styled(note, fg(t, "faint"))).centered().render(r, buf);
    }
    if let Some((rows, sel)) = c.slash.as_ref().filter(|_| focused) {
        slash_box(w, rows, *sel, talk, buf);
    }
    if scroll > 0 {
        // Scrolled back: how to come down again.
        let note = format!(" {} ", w.with("scrolled", &[("n", scroll.to_string())]));
        let x = talk.right().saturating_sub(note.width() as u16);
        buf.set_stringn(x, talk.bottom().saturating_sub(1), &note, note.width(), on(t, "bg", "dim"));
    }
}

/// The `/` picker over the bottom of the conversation, above the box:
/// the agent's commands, then its skills, the picked one lit.
fn slash_box(w: &Words, rows: &[SlashItem], sel: usize, talk: Rect, buf: &mut Buffer) {
    let t = w.t;
    const SHOWN: usize = 8;
    let n = rows.len().min(SHOWN);
    let h = (n + 1) as u16;
    if talk.height < h + 1 || talk.width < 20 {
        return;
    }
    let area = Rect { y: talk.bottom() - h, height: h, ..talk };
    // Over the conversation: what was drawn there goes first.
    ratatui::widgets::Clear.render(area, buf);
    fill(buf, area, t, "surface");
    let top = (sel + 1).saturating_sub(SHOWN);
    let more = rows.len().saturating_sub(SHOWN);
    let title = if more > 0 { format!(" {} · {} ", w.text("slash_title"), w.with("slash_more", &[("n", more.to_string())])) } else { format!(" {} ", w.text("slash_title")) };
    buf.set_stringn(area.x, area.y, "─".repeat(area.width as usize), area.width as usize, on(t, "border", "surface"));
    buf.set_stringn(area.x + 2, area.y, &title, area.width.saturating_sub(4) as usize, on(t, "dim", "surface"));
    let name_w = rows.iter().map(|r| r.name.width() + 1 + if r.hint.is_empty() { 0 } else { r.hint.width() + 1 }).max().unwrap_or(8).min(area.width as usize / 2);
    for (i, r) in rows.iter().enumerate().skip(top).take(SHOWN) {
        let y = area.y + 1 + (i - top) as u16;
        let picked = i == sel;
        let (fg_c, bg_c) = if picked { ("bg", "accent") } else { ("fg", "surface") };
        let line = Rect { y, height: 1, ..area };
        buf.set_style(line, on(t, fg_c, bg_c));
        let lead = if r.kind == SlashKind::Skill { r.insert.chars().next().unwrap_or('/') } else { '/' };
        let mut name = format!(" {lead}{}", r.name);
        if !r.hint.is_empty() {
            name.push(' ');
            name.push_str(&r.hint);
        }
        let name = clip(&name, name_w + 1);
        let pad = (name_w + 2).saturating_sub(name.width());
        let tag = if r.kind == SlashKind::Skill { format!("{} · ", w.text("slash_skill")) } else { String::new() };
        let desc = clip(&format!("{tag}{}", r.description), (area.width as usize).saturating_sub(name_w + 4));
        let desc_c = if picked { "bg" } else { "dim" };
        Line::from(vec![Span::styled(name, on(t, fg_c, bg_c).add_modifier(Modifier::BOLD)), Span::styled(" ".repeat(pad), on(t, fg_c, bg_c)), Span::styled(desc, on(t, desc_c, bg_c))]).render(line, buf);
    }
}

/// The lines of the record, made again only when it or the width changed.
/// The record's lines made again when the record, the width, whether the
/// agent works (its last steps stay open) or the theme's colours changed.
fn refresh(w: &Words, c: &Chat, width: u16) {
    let t = w.t;
    let rev = c.view.as_ref().map_or(0, |v| v.revision);
    let key = format!("{rev}:{width}:{}:{}:{:?}:{:?}:{:?}", c.working(), t.id, t.c("fg").color(), t.c("accent").color(), t.c("bg").color());
    if c.cache.borrow().as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let lines = c.view.as_ref().map(|v| record(w, v, width as usize, c.working())).unwrap_or_default();
    *c.cache.borrow_mut() = Some((key, lines));
}

/// Everything in the record, as lines `width` wide.
pub fn record(w: &Words, v: &ChatView, width: usize, working: bool) -> Vec<Line<'static>> {
    let t = w.t;
    let mut out: Vec<Line<'static>> = Vec::new();
    let shown: Vec<&ChatEntry> = v.entries.iter().filter(|e| !matches!(e.item, ChatItem::Thinking { .. })).collect();
    let mut i = 0;
    while i < shown.len() {
        // Tool calls in a row fold into one line of steps (the run still
        // growing at the end of a turn stays open).
        let run = shown[i..].iter().take_while(|e| matches!(e.item, ChatItem::ToolCall { .. })).count();
        let at_end = i + run == shown.len();
        if run >= STEP_RUN && !(at_end && working) {
            gap(&mut out);
            let names: Vec<&str> = shown[i..i + run].iter().filter_map(|e| if let ChatItem::ToolCall { name, .. } = &e.item { Some(name.as_str()) } else { None }).collect();
            let mut uniq: Vec<&str> = Vec::new();
            for n in names {
                if !uniq.contains(&n) {
                    uniq.push(n);
                }
            }
            let summary = w.with("steps", &[("n", run.to_string()), ("tools", uniq.join(", "))]);
            out.push(Line::from(vec![Span::styled(format!("  {} ", t.glyph("ok")), fg(t, "faint")), Span::styled(clip(&summary, width.saturating_sub(4)), fg(t, "faint"))]));
            tool_line(w, shown[i + run - 1], width, &mut out);
            i += run;
            continue;
        }
        item(w, shown[i], width, &mut out);
        i += 1;
    }
    for q in &v.queued {
        gap(&mut out);
        let lead = format!("  {} ", w.text("queued"));
        let room = width.saturating_sub(lead.width());
        for (n, l) in wrap(q, room).into_iter().enumerate() {
            let head = if n == 0 { lead.clone() } else { " ".repeat(lead.width()) };
            out.push(Line::from(vec![Span::styled(head, fg(t, "faint")), Span::styled(l, fg(t, "dim"))]));
        }
    }
    out
}

/// A blank line between things, never two.
fn gap(out: &mut Vec<Line<'static>>) {
    if out.last().is_some_and(|l| l.width() > 0) {
        out.push(Line::default());
    }
}

fn item(w: &Words, e: &ChatEntry, width: usize, out: &mut Vec<Line<'static>>) {
    let t = w.t;
    match &e.item {
        ChatItem::UserMessage { text } => {
            gap(out);
            let bar = Span::styled("▌ ", fg(t, "accent"));
            let lines = wrap(text.trim_end(), width.saturating_sub(2));
            let more = lines.len().saturating_sub(USER_LINES + 2);
            let keep = if more > 0 { USER_LINES } else { lines.len() };
            for l in lines.iter().take(keep) {
                out.push(Line::from(vec![bar.clone(), Span::styled(l.clone(), fg(t, "fg").add_modifier(Modifier::BOLD))]));
            }
            if more > 0 {
                out.push(Line::from(vec![bar.clone(), Span::styled(w.with("more_lines", &[("n", (lines.len() - keep).to_string())]), fg(t, "faint"))]));
            }
        }
        ChatItem::AgentText { text } => {
            gap(out);
            markdown(t, text, width, out);
        }
        ChatItem::Thinking { .. } => {}
        ChatItem::ToolCall { .. } => tool_line(w, e, width, out),
        ChatItem::Diff { file, hunks } => {
            let (added, removed) = hunks.iter().flat_map(|h| &h.lines).fold((0, 0), |(a, r), l| match l.kind {
                DiffLineKind::Added => (a + 1, r),
                DiffLineKind::Removed => (a, r + 1),
                DiffLineKind::Context => (a, r),
            });
            if !matches!(out.last().and_then(|l| l.spans.first()).map(|s| s.content.as_ref()), Some("  ✓ " | "  ✗ " | "  • ")) {
                gap(out);
            }
            out.push(Line::from(vec![
                Span::styled("  ± ", fg(t, "info")),
                Span::styled(clip(file, width.saturating_sub(16)), fg(t, "fg")),
                Span::styled(format!("  +{added}"), fg(t, "ok")),
                Span::styled(format!(" −{removed}"), fg(t, "err")),
            ]));
            let changed: Vec<_> = hunks.iter().flat_map(|h| &h.lines).filter(|l| l.kind != DiffLineKind::Context).collect();
            for l in changed.iter().take(DIFF_LINES) {
                let (mark, color) = if l.kind == DiffLineKind::Added { ("+", "ok") } else { ("−", "err") };
                out.push(Line::from(vec![Span::styled(format!("    {mark} "), fg(t, color)), Span::styled(clip(&l.text.replace('\t', "    "), width.saturating_sub(6)), fg(t, color))]));
            }
            if changed.len() > DIFF_LINES {
                out.push(Line::from(Span::styled(format!("    {}", w.with("more_lines", &[("n", (changed.len() - DIFF_LINES).to_string())])), fg(t, "faint"))));
            }
        }
        ChatItem::Plan { steps } => {
            gap(out);
            out.push(Line::from(Span::styled(format!("  {}", w.text("plan")), fg(t, "dim").add_modifier(Modifier::BOLD))));
            for s in steps {
                let (mark, color) = match s.status {
                    StepStatus::Completed => ("☑", "ok"),
                    StepStatus::InProgress => ("◐", "accent"),
                    StepStatus::Pending => ("☐", "dim"),
                };
                out.push(Line::from(vec![Span::styled(format!("  {mark} "), fg(t, color)), Span::styled(clip(&s.text, width.saturating_sub(5)), fg(t, if s.status == StepStatus::Completed { "dim" } else { "fg" }))]));
            }
        }
        ChatItem::PermissionRequest { tool, detail, state, .. } => {
            gap(out);
            match state {
                PermissionState::Pending => card(w, &w.with("asks", &[("tool", tool.clone())]), detail, None, width, out),
                s => out.push(settled(w, s, tool, width)),
            }
        }
        ChatItem::Ask { approval, text, options, state, reply, .. } => {
            gap(out);
            match state {
                PermissionState::Pending if *approval => card(w, &w.text("approve"), text, None, width, out),
                PermissionState::Pending => card(w, &w.text("question"), text, Some(options), width, out),
                PermissionState::Answered => {
                    out.push(Line::from(vec![Span::styled("  ? ", fg(t, "dim")), Span::styled(clip(text.lines().next().unwrap_or_default(), width.saturating_sub(4)), fg(t, "dim"))]));
                    let r = reply.clone().unwrap_or_default();
                    out.push(Line::from(vec![Span::styled("  ↳ ", fg(t, "accent")), Span::styled(clip(&r, width.saturating_sub(4)), fg(t, "fg"))]));
                }
                s => out.push(settled(w, s, text.lines().next().unwrap_or_default(), width)),
            }
        }
        ChatItem::Message { from, text } => {
            gap(out);
            out.push(Line::from(vec![Span::styled(format!("  {} ", t.glyph("agent")), fg(t, "accent2")), Span::styled(w.with("from", &[("from", from.clone())]), fg(t, "accent2").add_modifier(Modifier::BOLD))]));
            for l in wrap(text, width.saturating_sub(4)) {
                out.push(Line::from(Span::styled(format!("    {l}"), fg(t, "fg"))));
            }
        }
        ChatItem::Status { text } => {
            out.push(Line::from(Span::styled(format!("  · {}", clip(text, width.saturating_sub(4))), fg(t, "faint"))));
        }
        ChatItem::Error { text } => {
            gap(out);
            for (n, l) in wrap(text, width.saturating_sub(4)).into_iter().enumerate() {
                out.push(Line::from(Span::styled(format!("  {} {l}", if n == 0 { t.glyph("err") } else { " " }), fg(t, "err"))));
            }
        }
        ChatItem::Done { summary, ok } => {
            gap(out);
            let (g, color) = if *ok { (t.glyph("ok"), "ok") } else { (t.glyph("err"), "err") };
            let head = if summary.trim().is_empty() { w.text(if *ok { "done" } else { "failed" }) } else { summary.clone() };
            for (n, l) in wrap(&head, width.saturating_sub(4)).into_iter().enumerate() {
                out.push(Line::from(vec![Span::styled(format!("  {} ", if n == 0 { g } else { " " }), fg(t, color)), Span::styled(l, fg(t, "fg"))]));
            }
        }
    }
}

/// A tool call on one line: how it went, its name, what it was given.
fn tool_line(w: &Words, e: &ChatEntry, width: usize, out: &mut Vec<Line<'static>>) {
    let t = w.t;
    let ChatItem::ToolCall { name, input, status, .. } = &e.item else { return };
    let (mark, color) = match status {
        ToolStatus::Running => ("•", "accent"),
        ToolStatus::Ok => ("✓", "ok"),
        ToolStatus::Error => ("✗", "err"),
    };
    let room = width.saturating_sub(name.width() + 6);
    out.push(Line::from(vec![
        Span::styled(format!("  {mark} "), fg(t, color)),
        Span::styled(name.clone(), fg(t, "dim").add_modifier(Modifier::BOLD)),
        Span::styled(format!("  {}", clip(input.lines().next().unwrap_or_default(), room)), fg(t, "faint")),
    ]));
}

/// Something waiting for you: what it is, the detail, how to answer.
fn card(w: &Words, head: &str, detail: &str, options: Option<&Vec<String>>, width: usize, out: &mut Vec<Line<'static>>) {
    let t = w.t;
    let bar = Span::styled("┃ ", fg(t, "warn"));
    out.push(Line::from(vec![bar.clone(), Span::styled(format!("{} {head}", t.glyph("warn")), fg(t, "warn").add_modifier(Modifier::BOLD))]));
    let lines = wrap(detail.trim(), width.saturating_sub(4));
    for l in lines.iter().take(8) {
        out.push(Line::from(vec![bar.clone(), Span::styled(l.clone(), fg(t, "fg"))]));
    }
    if lines.len() > 8 {
        out.push(Line::from(vec![bar.clone(), Span::styled(w.with("more_lines", &[("n", (lines.len() - 8).to_string())]), fg(t, "faint"))]));
    }
    match options {
        Some(opts) if !opts.is_empty() => {
            for (n, o) in opts.iter().enumerate().take(9) {
                out.push(Line::from(vec![bar.clone(), Span::styled(format!("{} ", n + 1), fg(t, "accent").add_modifier(Modifier::BOLD)), Span::styled(clip(o, width.saturating_sub(6)), fg(t, "fg"))]));
            }
            out.push(Line::from(vec![bar.clone(), Span::styled(w.text("pick_or_write"), fg(t, "faint"))]));
        }
        Some(_) => out.push(Line::from(vec![bar.clone(), Span::styled(w.text("write_answer"), fg(t, "faint"))])),
        None => out.push(Line::from(vec![
            bar.clone(),
            Span::styled(w.answer.0.clone(), fg(t, "ok").add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {}   ", w.text("allow")), fg(t, "dim")),
            Span::styled(w.answer.1.clone(), fg(t, "err").add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {}", w.text("deny")), fg(t, "dim")),
        ])),
    }
}

/// A card that was answered, on one line.
fn settled(w: &Words, state: &PermissionState, what: &str, width: usize) -> Line<'static> {
    let t = w.t;
    let (key, color) = match state {
        PermissionState::Allowed => ("allowed", "ok"),
        PermissionState::Denied => ("denied", "err"),
        PermissionState::Expired => ("expired", "faint"),
        _ => ("answered", "dim"),
    };
    let head = w.text(key);
    Line::from(vec![Span::styled(format!("  {head} · "), fg(t, color)), Span::styled(clip(what, width.saturating_sub(head.width() + 6)), fg(t, "faint"))])
}

/// What is happening now, under the record (not kept: it moves).
fn tail(w: &Words, c: &Chat, width: usize, secs: f64, inside: bool) -> Vec<Line<'static>> {
    let t = w.t;
    let spin = t.spin(secs).to_string();
    let line = |text: String, color: &str| {
        vec![Line::default(), Line::from(vec![Span::styled(format!("  {spin} "), fg(t, "accent")), Span::styled(clip(&text, width.saturating_sub(6)), fg(t, color))])]
    };
    if c.starting {
        return line(w.with("starting", &[("agent", c.agent.clone())]), "dim");
    }
    match c.state {
        RunState::Working => {
            // Since the message this turn answers (or the start).
            let now = cosmo_core::model::now();
            let asked = c.view.as_ref().and_then(|v| v.entries.iter().rev().find(|e| matches!(e.item, ChatItem::UserMessage { .. })).map(|e| e.ts / 1000)).filter(|t| *t > 0).unwrap_or(c.started);
            let took = if asked > 0 { elapsed(now - asked) } else { String::new() };
            let what = if c.last_line.trim().is_empty() || c.last_line.width() > 80 { w.text("working") } else { c.last_line.trim().to_string() };
            let mut v = line(format!("{what}  {took}"), "dim");
            if let Some(l) = v.last_mut() {
                let (leave, key) = w.stop.clone();
                let how = if inside { w.with("esc_then_stops", &[("leave", leave), ("key", key)]) } else { w.with("esc_stops", &[("key", key)]) };
                l.spans.push(Span::styled(format!("   {how}"), fg(t, "faint")));
            }
            v
        }
        RunState::Waiting if c.waiting().is_none() => vec![Line::default(), Line::from(Span::styled(format!("  {} {}", t.glyph("warn"), w.text("in_terminal")), fg(t, "warn")))],
        RunState::WaitingOnAgent => line(w.text("on_agent"), "dim"),
        _ => vec![],
    }
}

fn elapsed(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m {:02}s", s / 60, s % 60),
        s => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

/// The box to write in: a rule, then the message with the real cursor.
/// The model and effort the session runs with, at the right of the
/// box's rule: a click on one lists the others (as `/model`, `/effort`).
fn choices(w: &Words, c: &Chat, area: Rect, buf: &mut Buffer, hits: &super::mouse::Hits) {
    let t = w.t;
    if c.kind.is_none() || area.width < 30 {
        return;
    }
    let model = if c.model.is_empty() || c.model == "default" { w.text("model_default_short") } else if c.model_label.is_empty() { c.model.clone() } else { c.model_label.clone() };
    let mut parts = vec![(format!(" {model} ▾ "), Act::ChatModel)];
    if !c.efforts.is_empty() {
        let effort = if c.effort == cosmo_core::providers::Effort::Default { w.text("effort_default_short") } else { format!("{:?}", c.effort).to_lowercase() };
        parts.push((format!(" {effort} ▾ "), Act::ChatEffort));
    }
    let total: usize = parts.iter().map(|(s, _)| s.width() + 1).sum();
    let room = area.width as usize / 2;
    if total > room {
        return;
    }
    let mut x = area.right() - 1 - total as u16;
    for (text, act) in parts {
        let wd = text.width() as u16;
        buf.set_string(x, area.y, &text, fg(t, "dim"));
        hits.add(Rect { x, y: area.y, width: wd, height: 1 }, act);
        x += wd + 1;
    }
}

fn composer(w: &Words, c: &Chat, area: Rect, buf: &mut Buffer, cursor: &Cell<Option<(u16, u16)>>, focused: bool, rows: &[(String, usize)]) {
    let t = w.t;
    let rule = Rect { height: 1, ..area };
    buf.set_stringn(rule.x, rule.y, "─".repeat(rule.width as usize), rule.width as usize, fg(t, if focused { "border_focus" } else { "border" }));
    let body = Rect { y: area.y + 1, height: area.height - 1, ..area };
    let lead = Span::styled("› ", fg(t, "accent").add_modifier(Modifier::BOLD));
    if c.draft.is_empty() {
        let hint = w.with("placeholder", &[("agent", c.agent.clone())]);
        Line::from(vec![lead, Span::styled(clip(&hint, body.width.saturating_sub(2) as usize), fg(t, "faint"))]).render(Rect { height: 1, ..body }, buf);
        if focused {
            cursor.set(Some((body.x + 2, body.y)));
        }
        return;
    }
    // The cursor's row and column, and the rows around it in sight.
    let (crow, ccol) = cursor_at(rows, c.cur);
    let h = body.height as usize;
    let top = (crow + 1).saturating_sub(h);
    for (i, (text, _)) in rows.iter().enumerate().skip(top).take(h) {
        let y = body.y + (i - top) as u16;
        let head = if i == 0 { lead.clone() } else { Span::raw("  ") };
        Line::from(vec![head, Span::styled(text.clone(), fg(t, "fg"))]).render(Rect { y, height: 1, ..body }, buf);
    }
    if focused {
        cursor.set(Some((body.x + 2 + ccol as u16, body.y + (crow - top) as u16)));
    }
}

/// The message cut into rows `width` wide (by character, so the cursor
/// can be found): each row with the index of its first character.
fn draft_rows(text: &str, width: usize) -> Vec<(String, usize)> {
    let width = width.max(4);
    let mut rows = vec![(String::new(), 0)];
    let mut w = 0;
    for (i, ch) in text.chars().enumerate() {
        if ch == '\n' {
            rows.push((String::new(), i + 1));
            w = 0;
            continue;
        }
        let cw = ch.width().unwrap_or(0);
        if w + cw > width {
            rows.push((String::new(), i));
            w = 0;
        }
        if let Some(r) = rows.last_mut() {
            r.0.push(ch);
        }
        w += cw;
    }
    rows
}

/// Where character `cur` is: (row, column).
fn cursor_at(rows: &[(String, usize)], cur: usize) -> (usize, usize) {
    let row = rows.iter().rposition(|(_, start)| *start <= cur).unwrap_or(0);
    let (text, start) = &rows[row];
    let col: usize = text.chars().take(cur - start).map(|c| c.width().unwrap_or(0)).sum();
    (row, col)
}

/// Markdown, as a terminal can show it: paragraphs wrapped, headings and
/// **bold** bold, `code` tinted, fenced code in a block of its own.
fn markdown(t: &Theme, text: &str, width: usize, out: &mut Vec<Line<'static>>) {
    let mut fence: Option<String> = None;
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            match fence.take() {
                Some(_) => out.push(Line::from(Span::styled(format!("  └{}", "─".repeat(width.saturating_sub(4).min(40))), fg(t, "faint")))),
                None => {
                    let lang = rest.trim();
                    let label = if lang.is_empty() { String::new() } else { format!(" {lang} ") };
                    out.push(Line::from(vec![Span::styled("  ┌", fg(t, "faint")), Span::styled(label, fg(t, "dim")), Span::styled("─".repeat(width.saturating_sub(4).min(40).saturating_sub(lang.width() + 2)), fg(t, "faint"))]));
                    fence = Some(lang.to_string());
                }
            }
            continue;
        }
        if fence.is_some() {
            out.push(Line::from(vec![Span::styled("  │ ", fg(t, "faint")), Span::styled(clip(&raw.replace('\t', "    "), width.saturating_sub(4)), fg(t, "info"))]));
            continue;
        }
        if trimmed.is_empty() {
            gap(out);
            continue;
        }
        // A heading, a list item, a quote: the mark kept, the text wrapped after it.
        let (lead, body, style) = if let Some(h) = trimmed.strip_prefix("#") {
            ("", h.trim_start_matches('#').trim().to_string(), fg(t, "accent").add_modifier(Modifier::BOLD))
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            ("│ ", q.to_string(), fg(t, "dim"))
        } else {
            ("", raw.trim_end().to_string(), fg(t, "fg"))
        };
        let indent = body.chars().take_while(|c| *c == ' ').count();
        let bullet = {
            let b = body.trim_start();
            if b.starts_with("- ") || b.starts_with("* ") || b.starts_with("+ ") {
                2
            } else {
                b.find(". ").filter(|i| *i <= 3 && b[..*i].chars().all(|c| c.is_ascii_digit())).map_or(0, |i| i + 2)
            }
        };
        let hang = indent + bullet;
        let room = width.saturating_sub(2 + lead.width());
        for (n, l) in wrap_by(&body, room, &|w: &str| w.replace("**", "").replace('`', "").width()).into_iter().enumerate() {
            let l = if n == 0 { l } else { format!("{}{}", " ".repeat(hang), l.trim_start()) };
            let mut spans = vec![Span::raw("  "), Span::styled(lead.to_string(), fg(t, "faint"))];
            spans.extend(inline(t, &l, style));
            out.push(Line::from(spans));
        }
    }
    if fence.is_some() {
        out.push(Line::from(Span::styled(format!("  └{}", "─".repeat(width.saturating_sub(4).min(40))), fg(t, "faint"))));
    }
}

/// `code` tinted and **bold** bold, the marks left out.
fn inline(t: &Theme, line: &str, base: Style) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut code, mut bold) = (false, false);
    let style = |code: bool, bold: bool| {
        let s = if code { fg(t, "accent2") } else { base };
        if bold { s.add_modifier(Modifier::BOLD) } else { s }
    };
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '`' {
            out.push(Span::styled(std::mem::take(&mut cur), style(code, bold)));
            code = !code;
        } else if ch == '*' && !code && chars.peek() == Some(&'*') {
            chars.next();
            out.push(Span::styled(std::mem::take(&mut cur), style(code, bold)));
            bold = !bold;
        } else {
            cur.push(ch);
        }
    }
    out.push(Span::styled(cur, style(code, bold)));
    out.retain(|s| !s.content.is_empty());
    out
}

/// Text wrapped at words to `width` columns (a long word is cut).
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    wrap_by(text, width, &|w: &str| w.width())
}

/// [`wrap`], a word's width measured by `measure` (Markdown's marks take none).
fn wrap_by(text: &str, width: usize, measure: &dyn Fn(&str) -> usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut w = 0;
        for word in para.split_inclusive(' ') {
            let ww = measure(word);
            if w + ww > width && w > 0 {
                out.push(line.trim_end().to_string());
                line.clear();
                w = 0;
            }
            if ww > width {
                for ch in word.chars() {
                    let cw = ch.width().unwrap_or(0);
                    if w + cw > width {
                        out.push(std::mem::take(&mut line));
                        w = 0;
                    }
                    line.push(ch);
                    w += cw;
                }
            } else {
                line.push_str(word);
                w += ww;
            }
        }
        out.push(line.trim_end().to_string());
    }
    out
}

/// At most `width` columns, with … when cut.
fn clip(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw + 1 > width {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

/// A chat for the preview: the first sample session, at work.
pub fn demo() -> Chat {
    use cosmo_core::session::{ChatSource, DiffHunk, DiffLine, PlanStep};
    let mut seq = 0;
    let mut e = |item: ChatItem| {
        seq += 1;
        ChatEntry { seq, ts: 0, key: None, item }
    };
    let tool = |name: &str, input: &str, status: ToolStatus| ChatItem::ToolCall { id: String::new(), name: name.into(), input: input.into(), output: None, status };
    let line = |kind: DiffLineKind, text: &str| DiffLine { kind, text: text.into() };
    let entries = vec![
        e(ChatItem::UserMessage { text: "The login page redirects forever after a session expires. Find out why and fix it; keep the tests passing.".into() }),
        e(ChatItem::Thinking { text: "Look at the middleware first.".into() }),
        e(ChatItem::AgentText { text: "I'll look at how the session check and the redirect meet.".into() }),
        e(tool("Read", "src/auth/middleware.rs", ToolStatus::Ok)),
        e(tool("Grep", "redirect_to_login", ToolStatus::Ok)),
        e(tool("Read", "src/auth/session.rs", ToolStatus::Ok)),
        e(tool("Bash", "cargo test auth", ToolStatus::Error)),
        e(ChatItem::AgentText {
            text: "Found it. The middleware sends anyone without a valid session to `/login`, and `/login` runs the same check: with an **expired** cookie (not a missing one) it sends you to itself, forever.".into(),
        }),
        e(ChatItem::Diff {
            file: "src/auth/middleware.rs".into(),
            hunks: vec![DiffHunk {
                header: "@@ -14,3 +14,4 @@".into(),
                lines: vec![
                    line(DiffLineKind::Context, "fn needs_login(path: &str, session: &Session) -> bool {"),
                    line(DiffLineKind::Removed, "    !session.is_valid()"),
                    line(DiffLineKind::Added, "    // An expired cookie on a public page is not a reason to leave it."),
                    line(DiffLineKind::Added, "    !session.is_valid() && !PUBLIC.contains(&path)"),
                ],
            }],
        }),
        e(ChatItem::Plan {
            steps: vec![
                PlanStep { text: "Find the loop".into(), status: StepStatus::Completed },
                PlanStep { text: "Leave public pages alone".into(), status: StepStatus::Completed },
                PlanStep { text: "A test for an expired cookie".into(), status: StepStatus::InProgress },
                PlanStep { text: "Run the auth tests".into(), status: StepStatus::Pending },
            ],
        }),
        e(ChatItem::AgentText {
            text: "A test for the expired cookie:\n\n```rust\n#[test]\nfn expired_cookie_stays_on_login() {\n    let s = Session::expired();\n    assert!(!needs_login(\"/login\", &s));\n}\n```".into(),
        }),
        e(tool("Bash", "cargo test auth", ToolStatus::Running)),
    ];
    let mut c = Chat::new("r1");
    c.agent = "Claude Code".into();
    // Its `/` list: Claude Code's commands, and your own (read, never written).
    c.kind = Some(cosmo_core::providers::AgentKind::CLAUDE_CODE);
    c.cwd = std::env::temp_dir().join("cosmo-nerd-tui-preview");
    c.state = RunState::Working;
    c.last_line = "Running cargo test auth".into();
    c.view = Some(ChatView { revision: 1, entries: entries.into(), source: ChatSource::ClaudeTranscript, queued: vec![], queued_ids: vec![], queue_paused: false, usage: None });
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, kind: SlashKind) -> SlashItem {
        let lead = if kind == SlashKind::Skill { "$" } else { "/" };
        SlashItem { name: name.into(), description: format!("{name} it"), hint: String::new(), kind, insert: format!("{lead}{name}") }
    }

    /// `/` opens the picker, letters narrow it, Tab puts the picked row in
    /// place of the word; a word written whole counts as picked.
    #[test]
    fn the_slash_picker_completes_a_word() {
        let mut c = Chat { slash_all: Some(vec![row("model", SlashKind::Command), row("memory", SlashKind::Command), row("pdf", SlashKind::Skill)]), ..Chat::new("r") };
        c.insert("/");
        c.update_slash();
        assert_eq!(c.slash.as_ref().map(|(r, _)| r.len()), Some(3));
        c.insert("me");
        c.update_slash();
        assert_eq!(c.slash.as_ref().map(|(r, _)| r.iter().map(|i| i.name.as_str()).collect::<Vec<_>>()), Some(vec!["memory"]));
        c.backspace();
        c.update_slash();
        c.slash_step(1);
        assert!(!c.slash_complete());
        c.slash_pick();
        assert_eq!((c.draft.as_str(), c.cur), ("/memory ", 8));
        c.update_slash();
        assert!(c.slash.is_none());
        // In the middle of a message, after a space; a skill's own sign.
        c.set_draft("look at this /pd".into());
        c.update_slash();
        c.slash_pick();
        assert_eq!(c.draft, "look at this $pdf ");
        c.set_draft("/model".into());
        c.update_slash();
        assert!(c.slash_complete());
        c.set_draft("a/b".into());
        c.update_slash();
        assert!(c.slash.is_none());
    }

    #[test]
    fn the_cursor_is_found_in_wrapped_rows() {
        let rows = draft_rows("hello world\nsecond", 6);
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), vec!["hello ", "world", "second"]);
        assert_eq!(cursor_at(&rows, 0), (0, 0));
        assert_eq!(cursor_at(&rows, 8), (1, 2));
        assert_eq!(cursor_at(&rows, 12), (2, 0));
        assert_eq!(cursor_at(&rows, 18), (2, 6));
    }

    #[test]
    fn the_message_is_edited_where_the_cursor_is() {
        let mut c = Chat::new("r");
        c.insert("fix the tests");
        c.home(false);
        c.insert("please ");
        assert_eq!(c.draft, "please fix the tests");
        c.home(true);
        c.delete_word();
        assert_eq!(c.draft, "please fix the ");
        c.delete_line();
        assert_eq!(c.draft, "");
        c.insert("one\ntwo words\nx");
        c.vertical(true);
        assert_eq!(c.cur, 5);
        c.vertical(true);
        assert_eq!(c.cur, 1);
        c.vertical(false);
        c.home(true);
        assert_eq!(c.cur, 13);
        c.delete_line();
        c.backspace();
        c.vertical(false);
        c.take();
        c.insert("çay ☕");
        c.backspace();
        c.left();
        c.left();
        c.delete();
        assert_eq!(c.draft, "ça ");
        assert_eq!(c.take(), "ça ");
        assert_eq!(c.cur, 0);
    }

    #[test]
    fn words_wrap_and_long_ones_are_cut() {
        assert_eq!(wrap("one two three", 8), vec!["one two", "three"]);
        assert_eq!(wrap("abcdefghijkl", 8), vec!["abcdefgh", "ijkl"]);
        assert_eq!(clip("a long name", 6), "a lon…");
    }
}
