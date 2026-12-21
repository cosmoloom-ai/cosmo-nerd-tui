//! A sheet: a list on the left (a small tree) and the picked entry's rows
//! on the right. The Project tab and Settings are sheets. The rows are
//! headings, text, switches, choices, fields, buttons and items; the keys
//! are `[keys.sheet]`.

use super::mouse::{Act, Hits};
use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Widget};
use unicode_width::UnicodeWidthStr;

/// One entry of the list on the left.
#[derive(Clone, Debug, Default)]
pub struct NavRow {
    pub id: String,
    pub label: String,
    /// How far in it sits (a Plan page is 1).
    pub depth: u16,
    /// A glyph name.
    pub icon: &'static str,
    /// A count or a mark, at the right.
    pub count: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Heading,
    /// A line of text (wrapped), not picked.
    Text,
    Toggle(bool),
    /// A value to step through (`in`/`out`, `pick`).
    Choice,
    /// A value typed on the command line.
    Input,
    Button,
    /// One of a list (a requirement, a note).
    Item,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub kind: Kind,
    pub id: String,
    pub label: String,
    pub value: String,
    /// More about it, under the rows while it is picked.
    pub detail: String,
    /// The value's colour (a palette name); "" for the usual.
    pub tone: &'static str,
    pub danger: bool,
}

impl Row {
    fn new(kind: Kind, id: &str, label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) -> Row {
        Row { kind, id: id.to_string(), label: label.into(), value: value.into(), detail: detail.into(), tone: "", danger: false }
    }
    pub fn heading(label: impl Into<String>) -> Row {
        Row::new(Kind::Heading, "", label, "", "")
    }
    pub fn text(label: impl Into<String>) -> Row {
        Row::new(Kind::Text, "", label, "", "")
    }
    pub fn toggle(id: &str, label: impl Into<String>, on: bool, detail: impl Into<String>) -> Row {
        Row::new(Kind::Toggle(on), id, label, "", detail)
    }
    pub fn choice(id: &str, label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) -> Row {
        Row::new(Kind::Choice, id, label, value, detail)
    }
    pub fn input(id: &str, label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) -> Row {
        Row::new(Kind::Input, id, label, value, detail)
    }
    pub fn button(id: &str, label: impl Into<String>, detail: impl Into<String>) -> Row {
        Row::new(Kind::Button, id, label, "", detail)
    }
    pub fn item(id: &str, label: impl Into<String>, value: impl Into<String>, detail: impl Into<String>) -> Row {
        Row::new(Kind::Item, id, label, value, detail)
    }
    pub fn tone(mut self, tone: &'static str) -> Row {
        self.tone = tone;
        self
    }
    pub fn danger(mut self) -> Row {
        self.danger = true;
        self
    }
    pub fn selectable(&self) -> bool {
        !matches!(self.kind, Kind::Heading | Kind::Text)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub title: String,
    pub nav: Vec<NavRow>,
    pub nav_sel: usize,
    /// The keys go to the rows (else to the list on the left).
    pub in_rows: bool,
    pub rows: Vec<Row>,
    pub sel: usize,
    /// What is going on (an agent at work), above the rows.
    pub busy: Option<String>,
    /// The keys the open entry has: (sheet action, what it does here).
    pub keys: Vec<(&'static str, String)>,
}

impl Sheet {
    pub fn nav_id(&self) -> &str {
        self.nav.get(self.nav_sel).map(|n| n.id.as_str()).unwrap_or("")
    }

    pub fn row(&self) -> Option<&Row> {
        self.rows.get(self.sel).filter(|r| r.selectable())
    }

    pub fn row_id(&self) -> &str {
        self.row().map(|r| r.id.as_str()).unwrap_or("")
    }

    /// New rows: the pick stays on the row with the same id, else near
    /// where it was, on one that can be picked.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        let id = self.row_id().to_string();
        let at = self.sel;
        self.rows = rows;
        self.sel = self.rows.iter().position(|r| r.selectable() && !id.is_empty() && r.id == id).unwrap_or(at);
        self.settle(1);
    }

    /// Onto a row that can be picked, looking `dir` first.
    fn settle(&mut self, dir: isize) {
        let n = self.rows.len();
        if n == 0 {
            self.sel = 0;
            return;
        }
        self.sel = self.sel.min(n - 1);
        if self.rows[self.sel].selectable() {
            return;
        }
        for d in [dir, -dir] {
            let mut i = self.sel as isize;
            while (0..n as isize).contains(&i) {
                if self.rows[i as usize].selectable() {
                    self.sel = i as usize;
                    return;
                }
                i += d;
            }
        }
    }

    /// The pick moves `d` rows (or entries of the list).
    pub fn step(&mut self, d: isize) {
        if !self.in_rows {
            let n = self.nav.len();
            if n > 0 {
                self.nav_sel = (self.nav_sel as isize + d).clamp(0, n as isize - 1) as usize;
            }
            return;
        }
        let n = self.rows.len() as isize;
        for _ in 0..d.unsigned_abs().max(1) {
            let mut i = self.sel as isize + d.signum();
            while (0..n).contains(&i) && !self.rows[i as usize].selectable() {
                i += d.signum();
            }
            if !(0..n).contains(&i) {
                break;
            }
            self.sel = i as usize;
        }
    }

    /// The rows get the keys, on their first row that can be picked.
    pub fn enter_rows(&mut self) -> bool {
        if !self.rows.iter().any(Row::selectable) {
            return false;
        }
        self.in_rows = true;
        self.settle(1);
        true
    }
}

fn fg(t: &Theme, name: &str) -> Style {
    Style::default().fg(t.c(name).color())
}

fn cut(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if out.width() + 2 > w {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// `text` in lines of at most `w` columns, at spaces where it can.
pub fn wrap(text: &str, w: usize) -> Vec<String> {
    let w = w.max(8);
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split(' ') {
            let extra = if line.is_empty() { word.width() } else { line.width() + 1 + word.width() };
            if extra > w && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
            while line.width() > w {
                let head: String = line.chars().scan(0, |n, c| {
                    *n += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                    (*n <= w).then_some(c)
                }).collect();
                let rest = line[head.len()..].to_string();
                out.push(head);
                line = rest;
            }
        }
        out.push(line);
    }
    out
}

/// A sheet over the screen (Settings): a framed box in the middle.
pub fn overlay(t: &Theme, s: &Sheet, km: &crate::core::keymap::Keymap, area: Rect, buf: &mut Buffer, hits: &Hits, secs: f64) {
    let w = (area.width.saturating_sub(4)).min(118).max(area.width.min(40));
    let h = (area.height.saturating_sub(4)).min(40).max(area.height.min(12));
    let r = Rect { x: area.x + area.width.saturating_sub(w) / 2, y: area.y + area.height.saturating_sub(h) / 2, width: w, height: h }.intersection(area);
    if r.width < 20 || r.height < 6 {
        return;
    }
    // A click beside it closes it; one in it, on nothing, does nothing.
    hits.add(area, Act::Away);
    hits.add(r, Act::Sheet);
    ratatui::widgets::Clear.render(r, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(t.border().set())
        .border_style(fg(t, "border_focus"))
        .style(Style::default().fg(t.c("fg").color()).bg(t.c("raised").color()))
        .title(Line::from(vec![Span::raw(" "), Span::styled(t.title(&s.title), fg(t, "fg").add_modifier(Modifier::BOLD)), Span::raw(" ")]));
    let inner = block.inner(r);
    block.render(r, buf);
    draw(t, s, km, Rect { x: inner.x + 1, width: inner.width.saturating_sub(2), ..inner }, buf, hits, secs);
}

/// A sheet in `area`: the list, a rule, the rows, what the picked row is, the keys.
pub fn draw(t: &Theme, s: &Sheet, km: &crate::core::keymap::Keymap, area: Rect, buf: &mut Buffer, hits: &Hits, secs: f64) {
    if area.width < 12 || area.height < 3 {
        return;
    }
    hits.add(area, Act::Sheet);
    let nav_w = s.nav.iter().map(|n| n.label.width() + n.depth as usize * 2 + n.count.width() + 5).max().unwrap_or(0).clamp(14, 30) as u16;
    let nav_w = nav_w.min(area.width / 3);
    let left = Rect { width: nav_w, ..area };
    let rule_x = area.x + nav_w + 1;
    let right = Rect { x: rule_x + 2, width: area.right().saturating_sub(rule_x + 2), ..area };
    // The list.
    for (i, n) in s.nav.iter().enumerate().take(left.height as usize) {
        let y = left.y + i as u16;
        let row = Rect { y, height: 1, ..left };
        let sel = i == s.nav_sel;
        let style = match (sel, s.in_rows) {
            (true, false) => Style::default().fg(t.c("fg").color()).bg(t.c("selection").color()).add_modifier(Modifier::BOLD),
            (true, true) => fg(t, "accent").add_modifier(Modifier::BOLD),
            _ => fg(t, if n.depth > 0 { "dim" } else { "fg" }),
        };
        let indent = " ".repeat(n.depth as usize * 2);
        let icon = if n.icon.is_empty() { String::new() } else { format!("{} ", t.glyph(n.icon)) };
        let room = (nav_w as usize).saturating_sub(indent.width() + icon.width() + n.count.width() + 2);
        let label = format!(" {indent}{icon}{}", cut(&n.label, room));
        let pad = (nav_w as usize).saturating_sub(label.width() + n.count.width() + 1);
        buf.set_style(row, if sel && !s.in_rows { style } else { Style::default() });
        Line::from(vec![Span::styled(label, style), Span::raw(" ".repeat(pad)), Span::styled(n.count.clone(), fg(t, "faint")), Span::raw(" ")]).render(row, buf);
        hits.add(row, Act::Nav(i));
    }
    // The rule between.
    for y in area.y..area.bottom() {
        if rule_x < area.right() {
            buf[(rule_x, y)].set_symbol("│").set_style(fg(t, "border"));
        }
    }
    if right.width < 8 {
        return;
    }
    // The keys, at the foot.
    let mut foot: Vec<Span> = vec![];
    let mut foot_acts: Vec<Option<Act>> = vec![];
    let mut used = 0;
    for (action, what) in &s.keys {
        let Some(k) = km.labels(&format!("sheet.{action}")).into_iter().next() else { continue };
        // Only whole keys: one that does not fit is left out.
        let w = k.width() + what.width() + 4;
        if used + w > right.width as usize {
            break;
        }
        used += w;
        foot.push(Span::styled(format!(" {k} "), fg(t, "accent").add_modifier(Modifier::BOLD)));
        foot_acts.push(Some(Act::SheetKey(action)));
        foot.push(Span::styled(format!("{what}  "), fg(t, "dim")));
        foot_acts.push(Some(Act::SheetKey(action)));
    }
    let foot_h = u16::from(!foot.is_empty());
    // What the picked row is.
    let detail = s.row().map(|r| r.detail.clone()).unwrap_or_default();
    let detail_lines: Vec<String> = if detail.is_empty() { vec![] } else { wrap(&detail, right.width as usize).into_iter().take(4).collect() };
    let detail_h = if detail_lines.is_empty() { 0 } else { detail_lines.len() as u16 + 1 };
    let busy_h = u16::from(s.busy.is_some()) * 2;
    let body = Rect { y: right.y + busy_h, height: right.height.saturating_sub(foot_h + detail_h + busy_h), ..right };
    if let Some(b) = &s.busy {
        let spin = t.spin(secs).to_string();
        Line::from(vec![Span::styled(format!("{spin} "), fg(t, "accent")), Span::styled(cut(b, right.width as usize - 2), fg(t, "accent"))]).render(Rect { height: 1, ..right }, buf);
    }
    // The rows, as lines (text wraps), scrolled to keep the pick in view.
    let lw = s.rows.iter().filter(|r| matches!(r.kind, Kind::Toggle(_) | Kind::Choice | Kind::Input)).map(|r| r.label.width()).max().unwrap_or(0).min(body.width as usize / 2);
    let mut lines: Vec<(Line, Option<usize>)> = vec![];
    let mut sel_line = 0;
    let width = body.width as usize;
    for (i, r) in s.rows.iter().enumerate() {
        let picked = s.in_rows && i == s.sel;
        if i == s.sel {
            sel_line = lines.len();
        }
        match &r.kind {
            Kind::Heading => {
                if !lines.is_empty() {
                    lines.push((Line::from(""), None));
                }
                lines.push((Line::styled(t.title(&r.label), fg(t, "accent").add_modifier(Modifier::BOLD)), None));
            }
            Kind::Text => {
                for l in wrap(&r.label, width) {
                    lines.push((Line::styled(l, fg(t, if r.tone.is_empty() { "fg" } else { r.tone })), None));
                }
            }
            kind => {
                let label_style = if r.danger { fg(t, "err") } else { fg(t, "fg") };
                let label_style = if picked { label_style.add_modifier(Modifier::BOLD) } else { label_style };
                let tone = if r.tone.is_empty() { "dim" } else { r.tone };
                let spans = match kind {
                    Kind::Toggle(on) => {
                        let mark = if *on { "[x]" } else { "[ ]" };
                        vec![Span::styled(format!("{mark} "), fg(t, if *on { "ok" } else { "faint" })), Span::styled(cut(&r.label, width.saturating_sub(4)), label_style)]
                    }
                    Kind::Choice | Kind::Input => {
                        let value = if r.value.is_empty() { "—".to_string() } else { r.value.clone() };
                        let value = if picked && *kind == Kind::Choice { format!("‹ {value} ›") } else { value };
                        let room = width.saturating_sub(lw + 2);
                        vec![Span::styled(format!("{:<lw$}  ", cut(&r.label, lw)), label_style), Span::styled(cut(&value, room), fg(t, if *kind == Kind::Input && r.value.is_empty() { "faint" } else { tone }))]
                    }
                    Kind::Button => vec![Span::styled(format!("{} ", t.glyph("arrow")), fg(t, "accent")), Span::styled(cut(&r.label, width.saturating_sub(3)), if r.danger { label_style } else { fg(t, "accent").add_modifier(if picked { Modifier::BOLD } else { Modifier::empty() }) })],
                    _ => {
                        let vw = r.value.width().min(width / 2);
                        let room = width.saturating_sub(vw + 2);
                        let label = cut(&r.label, room);
                        let pad = width.saturating_sub(label.width() + vw);
                        vec![Span::styled(label, label_style), Span::raw(" ".repeat(pad)), Span::styled(cut(&r.value, vw), fg(t, tone))]
                    }
                };
                let mut l = Line::from(spans);
                if picked {
                    l = l.style(Style::default().bg(t.c("selection").color()));
                } else if i == s.sel {
                    l = l.style(Style::default().bg(t.c("surface").color()));
                }
                lines.push((l, Some(i)));
            }
        }
    }
    let h = body.height as usize;
    let top = (sel_line + 1).saturating_sub(h);
    for (n, (l, i)) in lines.into_iter().skip(top).take(h).enumerate() {
        let row = Rect { y: body.y + n as u16, height: 1, ..body };
        if let Some(i) = i {
            if i == s.sel {
                buf.set_style(row, Style::default().bg(t.c(if s.in_rows { "selection" } else { "surface" }).color()));
            }
            hits.add(row, Act::Row(i));
        }
        l.render(row, buf);
    }
    if detail_h > 0 {
        let d = Rect { y: body.bottom() + 1, height: detail_h - 1, ..right };
        Paragraph::new(detail_lines.into_iter().map(|l| Line::styled(l, fg(t, "dim"))).collect::<Vec<_>>()).render(d, buf);
    }
    if foot_h > 0 {
        let row = Rect { y: right.bottom() - 1, height: 1, ..right };
        let line = Line::from(foot);
        hits.spans(row, &line, &foot_acts);
        line.render(row, buf);
    }
}
