//! The bar at the foot of a diagram for asking an agent to change it, as
//! in the Cosmo app: what is written, where it goes (a quick change by the
//! default agent, a new session, or a session that runs), and the agent
//! at work on a quick change.

use super::model::{Focus, Model};
use super::mouse::Act;
use super::widgets::{cut, fg, panel};
use crate::theme::{Icons, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};
use unicode_width::UnicodeWidthStr;

/// Where a request goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// The default agent changes the drawing at once (no session).
    #[default]
    Quick,
    /// A new session gets it.
    NewTask,
    /// A session that runs gets it (its id).
    Run(String),
}

impl Target {
    /// `quick`, `new`, `run:<id>`: in menus and on the command line.
    pub fn key(&self) -> String {
        match self {
            Target::Quick => "quick".into(),
            Target::NewTask => "new".into(),
            Target::Run(id) => format!("run:{id}"),
        }
    }

    pub fn from_key(k: &str) -> Option<Target> {
        match k {
            "quick" => Some(Target::Quick),
            "new" => Some(Target::NewTask),
            _ => k.strip_prefix("run:").filter(|id| !id.is_empty()).map(|id| Target::Run(id.to_string())),
        }
    }
}

/// The bar's state.
#[derive(Debug, Default)]
pub struct Ask {
    /// What is written (one line), and the cursor in it (in characters).
    pub text: String,
    pub cur: usize,
    pub target: Target,
    /// A quick change at work: the agent's name, and since when (`secs`).
    pub busy: Option<(String, f64)>,
}

impl Ask {
    fn byte(&self, i: usize) -> usize {
        self.text.char_indices().nth(i).map_or(self.text.len(), |(b, _)| b)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// Text at the cursor (line breaks become spaces: the bar is a line).
    pub fn insert(&mut self, s: &str) {
        let s = s.replace("\r\n", " ").replace(['\n', '\r'], " ");
        let b = self.byte(self.cur);
        self.text.insert_str(b, &s);
        self.cur += s.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cur == 0 {
            return;
        }
        let (a, b) = (self.byte(self.cur - 1), self.byte(self.cur));
        self.text.replace_range(a..b, "");
        self.cur -= 1;
    }

    pub fn delete(&mut self) {
        if self.cur >= self.len() {
            return;
        }
        let (a, b) = (self.byte(self.cur), self.byte(self.cur + 1));
        self.text.replace_range(a..b, "");
    }

    pub fn left(&mut self) {
        self.cur = self.cur.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cur = (self.cur + 1).min(self.len());
    }

    /// To the start, or (`end`) the end.
    pub fn home(&mut self, end: bool) {
        self.cur = if end { self.len() } else { 0 };
    }

    /// The word before the cursor (and the spaces after it).
    pub fn delete_word(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.cur.min(chars.len());
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        let (a, b) = (self.byte(i), self.byte(self.cur));
        self.text.replace_range(a..b, "");
        self.cur = i;
    }

    /// Everything before the cursor.
    pub fn delete_line(&mut self) {
        let b = self.byte(self.cur);
        self.text.replace_range(..b, "");
        self.cur = 0;
    }

    /// What is written, and the bar empty.
    pub fn take(&mut self) -> String {
        self.cur = 0;
        std::mem::take(&mut self.text)
    }
}

/// Rows the bar takes.
const ROWS: u16 = 3;

/// Where the bar goes in the canvas: centred near its foot. None: no room.
pub fn rect(canvas: Rect) -> Option<Rect> {
    if canvas.height < ROWS + 4 || canvas.width < 30 {
        return None;
    }
    let width = canvas.width.saturating_sub(6).min(96);
    Some(Rect { x: canvas.x + (canvas.width - width) / 2, y: canvas.bottom() - ROWS - 1, width, height: ROWS })
}

/// What the target shows: an icon and words.
fn target_words(t: &Theme, m: &Model) -> (String, String) {
    match &m.ask.target {
        Target::Quick => (t.glyph("agent").to_string(), t.text_with("ask.quick", &|k| (k == "agent").then(|| m.ask_agent.clone()))),
        Target::NewTask => (t.glyph("plus").to_string(), t.text("ask.new")),
        Target::Run(id) => {
            let title = m.sessions.iter().find(|s| s.id == *id).map(|s| s.title.clone()).unwrap_or_else(|| id.clone());
            (t.glyph("session").to_string(), title)
        }
    }
}

/// The bar over the canvas's foot; a click in it goes in, one on where
/// it goes picks another place.
pub fn draw(t: &Theme, m: &Model, canvas: Rect, buf: &mut Buffer) {
    let Some(r) = rect(canvas) else { return };
    let ask = &m.ask;
    let focused = m.inside && m.focus == Focus::Ask;
    // A column of canvas kept clear each side: the bar stands apart from
    // the lines under it.
    let margin = Rect { x: r.x.saturating_sub(1).max(canvas.x), width: (r.width + 2).min(canvas.right() - r.x.saturating_sub(1).max(canvas.x)), ..r };
    Clear.render(margin, buf);
    buf.set_style(margin, Style::default().bg(t.c("bg").color()));
    let block = panel(t, "", "", focused);
    let inner = block.inner(r);
    block.render(r, buf);
    m.hits.add(r, Act::Ask);
    if inner.width < 10 || inner.height == 0 {
        return;
    }
    let y = inner.y + inner.height / 2;
    let lead = format!("{} ", t.glyph("star"));
    let lead_w = lead.width() as u16;
    buf.set_string(inner.x, y, &lead, fg(t, "accent"));
    let x0 = inner.x + lead_w;
    let room = inner.right().saturating_sub(x0);
    if let Some((agent, since)) = &ask.busy {
        // At work: what is going on, and for how long.
        let secs = (m.secs - since).max(0.) as u64;
        let words = t.text_with("ask.working", &|k| (k == "agent").then(|| agent.clone()));
        let line = format!("{} {words}  {secs}s", t.spin(m.secs));
        buf.set_string(x0, y, cut(&line, room as usize), fg(t, "dim"));
        return;
    }
    // Where it goes, at the right: icon, words, a mark to change it, the
    // send key.
    let (icon, words) = target_words(t, m);
    let send = if t.icons == Icons::Ascii { " > ".to_string() } else { " ↵ ".to_string() };
    let words = cut(&words, (room as usize / 3).max(8));
    let target = format!(" {icon} {words} ▾");
    let (tw, sw) = (target.width() as u16, send.width() as u16);
    let field_w = room.saturating_sub(tw + sw + 1);
    let tx = x0 + field_w + 1;
    buf.set_string(tx, y, &target, fg(t, "dim"));
    m.hits.add(Rect { x: tx, y: r.y, width: tw, height: r.height }, Act::AskTarget);
    buf.set_string(tx + tw, y, &send, fg(t, "accent").add_modifier(Modifier::BOLD));
    m.hits.add(Rect { x: tx + tw, y: r.y, width: sw, height: r.height }, Act::AskSend);
    if ask.text.is_empty() {
        let placeholder = match m.doc.as_ref().and_then(|d| d.picked_label()) {
            Some(label) => t.text_with("ask.selection", &|k| (k == "what").then(|| label.clone())),
            None => t.text("ask.placeholder"),
        };
        Line::from(Span::styled(cut(&placeholder, field_w as usize), fg(t, "faint"))).render(Rect { x: x0, y, width: field_w, height: 1 }, buf);
        if focused {
            m.cursor.set(Some((x0, y)));
        }
        return;
    }
    // The part of the text with the cursor in sight.
    let chars: Vec<char> = ask.text.chars().collect();
    let width_of = |cs: &[char]| cs.iter().collect::<String>().width();
    let mut start = 0;
    while start < ask.cur && width_of(&chars[start..ask.cur]) >= field_w as usize {
        start += 1;
    }
    let mut shown = String::new();
    for ch in &chars[start..] {
        if (shown.width() + ch.to_string().width()) > field_w as usize {
            break;
        }
        shown.push(*ch);
    }
    buf.set_string(x0, y, &shown, fg(t, "fg"));
    if focused {
        let cx = x0 + width_of(&chars[start..ask.cur.min(chars.len())]) as u16;
        m.cursor.set(Some((cx.min(x0 + field_w), y)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_edits_a_line() {
        let mut a = Ask::default();
        a.insert("add a cache");
        a.home(false);
        a.insert("please ");
        assert_eq!((a.text.as_str(), a.cur), ("please add a cache", 7));
        a.home(true);
        a.delete_word();
        assert_eq!(a.text, "please add a ");
        a.backspace();
        a.insert("\nböx");
        assert_eq!(a.text, "please add a böx");
        a.left();
        a.left();
        a.delete();
        assert_eq!(a.text, "please add a bx");
        a.delete_line();
        assert_eq!((a.text.as_str(), a.cur), ("x", 0));
        assert_eq!(a.take(), "x");
        assert!(a.text.is_empty());
    }

    #[test]
    fn targets_round_trip_by_key() {
        for t in [Target::Quick, Target::NewTask, Target::Run("r1".into())] {
            assert_eq!(Target::from_key(&t.key()), Some(t));
        }
        assert_eq!(Target::from_key("run:"), None);
    }
}
