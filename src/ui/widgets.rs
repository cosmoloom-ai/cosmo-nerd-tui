//! Drawing pieces every layout uses, all in the theme's terms.

use super::model::{Model, SessionRow, State, WorktreeRow};
use crate::theme::Theme;
use crate::theme::art::{Anchor, Fit, draw_pixels};
use crate::theme::font;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding, Paragraph, Widget};
use unicode_width::UnicodeWidthStr;

pub fn fg(t: &Theme, c: &str) -> Style {
    Style::default().fg(t.c(c).color())
}

pub fn on(t: &Theme, f: &str, b: &str) -> Style {
    Style::default().fg(t.c(f).color()).bg(t.c(b).color())
}

/// Paint `area` with a background.
pub fn fill(buf: &mut Buffer, area: Rect, t: &Theme, bg: &str) {
    buf.set_style(area, Style::default().bg(t.c(bg).color()).fg(t.c("fg").color()));
}

/// A panel: the theme's border, a title with an icon, its own background.
pub fn panel<'a>(t: &Theme, title: &str, icon: &str, focused: bool) -> Block<'a> {
    let border = if focused { "border_focus" } else { "border" };
    let mut b = Block::default()
        .borders(if t.border.visible() { Borders::ALL } else { Borders::NONE })
        .border_set(t.border.set())
        .border_style(fg(t, border))
        .style(on(t, "fg", "surface"))
        .padding(Padding::horizontal(1));
    if !title.is_empty() {
        let mut spans = vec![Span::raw(" ")];
        if !icon.is_empty() {
            spans.push(Span::styled(format!("{} ", t.glyph(icon)), fg(t, if focused { "accent" } else { "dim" })));
        }
        spans.push(Span::styled(t.title(title), fg(t, if focused { "fg" } else { "dim" }).add_modifier(Modifier::BOLD)));
        spans.push(Span::raw(" "));
        b = b.title(Line::from(spans));
    }
    b
}

/// A session's state mark: the spinner while it works.
pub fn state_mark(t: &Theme, s: State, secs: f64) -> Span<'static> {
    let (g, c) = s.look();
    let text = if s == State::Working { t.spin(secs).to_string() } else { t.glyph(g).to_string() };
    Span::styled(text, fg(t, c))
}

/// Text cut to `w` columns with an ellipsis.
pub fn cut(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        if out.width() + ch.to_string().width() + 1 > w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// One session in a list: mark, title, agent, and a second line with the
/// branch and what it last did.
pub fn session_lines(t: &Theme, s: &SessionRow, width: u16, selected: bool, secs: f64) -> Vec<Line<'static>> {
    let w = width as usize;
    let sel = if selected { on(t, "fg", "selection") } else { Style::default() };
    let agent = cut(&s.agent, 12);
    let title_w = w.saturating_sub(agent.width() + 4);
    let title = cut(&s.title, title_w);
    let pad = w.saturating_sub(2 + title.width() + agent.width() + 1);
    let first = Line::from(vec![
        state_mark(t, s.state, secs),
        Span::raw(" "),
        Span::styled(title, if selected { fg(t, "fg").add_modifier(Modifier::BOLD) } else { fg(t, "fg") }),
        Span::raw(" ".repeat(pad)),
        Span::styled(agent, fg(t, "dim")),
        Span::raw(" "),
    ])
    .style(sel);
    let branch = s.branch.as_deref().map(|b| format!("{} {b}", t.glyph("branch"))).unwrap_or_default();
    let rest = cut(&s.last, w.saturating_sub(branch.width() + 5));
    let second = Line::from(vec![
        Span::raw("  "),
        Span::styled(branch, fg(t, "info")),
        Span::styled(format!("  {rest}"), fg(t, if s.state == State::Waiting { "warn" } else { "faint" })),
    ])
    .style(sel);
    vec![first, second]
}

/// A worktree: branch, ahead / dirty counts, the radar chip.
pub fn worktree_line(t: &Theme, w: &WorktreeRow) -> Line<'static> {
    let mut v = vec![Span::styled(format!("{} ", t.glyph(if w.is_main { "folder" } else { "worktree" })), fg(t, if w.is_main { "accent2" } else { "info" })), Span::styled(w.branch.clone(), fg(t, "fg"))];
    if w.ahead > 0 {
        v.push(Span::styled(format!(" {}{}", t.glyph("ahead"), w.ahead), fg(t, "ok")));
    }
    if w.dirty > 0 {
        v.push(Span::styled(format!(" {}{}", t.glyph("dirty"), w.dirty), fg(t, "warn")));
    }
    if let Some((conflict, n)) = w.radar {
        v.push(Span::styled(format!(" {}{n}", t.glyph("merge")), fg(t, if conflict { "err" } else { "warn" }).add_modifier(Modifier::BOLD)));
    }
    Line::from(v)
}

/// A meter: `label` then the bar.
pub fn meter(t: &Theme, frac: f32, width: usize, color: &str) -> Vec<Span<'static>> {
    let (a, b) = t.meter(frac, width);
    vec![Span::styled(a, fg(t, color)), Span::styled(b, fg(t, "faint"))]
}

/// Powerline-style segments, left to right: (text, fg, bg).
pub fn segments(t: &Theme, parts: &[(String, &str, &str)]) -> Line<'static> {
    let mut v = vec![];
    let sep = t.glyph("sep_left").to_string();
    for (i, (text, f, b)) in parts.iter().enumerate() {
        v.push(Span::styled(format!(" {text} "), on(t, f, b)));
        let next_bg = parts.get(i + 1).map(|p| p.2).unwrap_or("bg");
        v.push(Span::styled(sep.clone(), on(t, b, next_bg)));
    }
    Line::from(v)
}

/// Key hints: `key` in a cap, then what it does.
pub fn hints(t: &Theme, hints: &[(String, String)]) -> Line<'static> {
    let mut v = vec![];
    for (k, what) in hints {
        v.push(Span::styled(format!(" {k} "), on(t, "bg", "dim").add_modifier(Modifier::BOLD)));
        v.push(Span::styled(format!(" {what}  "), fg(t, "dim")));
    }
    Line::from(v)
}

/// Draw a theme's art slot; true when there was art to draw.
pub fn art(t: &Theme, slot: &str, area: Rect, buf: &mut Buffer, secs: f64) -> bool {
    match t.art(slot) {
        Some(a) => {
            a.draw(area, buf, secs, t.c("surface"));
            true
        }
        None => false,
    }
}

/// The banner: the theme's banner art, else its banner text in the block
/// font with a drop shadow, else the workspace name in plain bold.
pub fn banner(t: &Theme, text_fallback: &str, area: Rect, buf: &mut Buffer, secs: f64) {
    if art(t, "banner", area, buf, secs) {
        return;
    }
    let text = t.banner.clone().unwrap_or_default();
    if !text.is_empty() && font::covers(&text) && area.height >= 3 {
        let ink = font::render(&text, t.c("accent"));
        let shadow = font::render(&text, t.c("accent2"));
        // Shadow one pixel right and down, then the letters over it.
        let mut img = crate::theme::art::Image::new(ink.w + 1, ink.h + 1);
        for y in 0..shadow.h {
            for x in 0..shadow.w {
                if shadow.get(x, y).is_some() {
                    img.set(x + 1, y + 1, shadow.get(x, y));
                }
            }
        }
        for y in 0..ink.h {
            for x in 0..ink.w {
                if ink.get(x, y).is_some() {
                    img.set(x, y, ink.get(x, y));
                }
            }
        }
        draw_pixels(&img, Fit::Native, Anchor::Left, area, buf, t.c("surface"));
        return;
    }
    Paragraph::new(Line::styled(t.title(text_fallback), fg(t, "accent").add_modifier(Modifier::BOLD))).render(area, buf);
}

/// The selected session's screen in a panel.
pub fn terminal(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    let title = m.selected_session().map(|s| format!("{} · {}", s.agent, s.title)).unwrap_or_default();
    let block = panel(t, &title, "terminal", focused);
    let inner = block.inner(area);
    block.render(area, buf);
    fill(buf, inner, t, "bg");
    let p = Paragraph::new(ansi_lines(t, &m.term)).style(on(t, "fg", "bg"));
    p.render(inner.inner(ratatui::layout::Margin { horizontal: 1, vertical: 0 }), buf);
    // The agent's cursor.
    let row = inner.y + m.term.len() as u16 + 1;
    if row < inner.y + inner.height
        && let Some(c) = buf.cell_mut((inner.x + 1, row))
    {
        let blink = ((m.secs * 2.) as u64).is_multiple_of(2);
        if blink {
            c.set_symbol("█").set_fg(t.c("accent").color());
        }
    }
}

/// Lines in the 16 terminal colours, in the theme's.
pub fn ansi_lines(t: &Theme, lines: &[Line<'static>]) -> Vec<Line<'static>> {
    let map = |c: Option<ratatui::style::Color>| match c {
        Some(ratatui::style::Color::Indexed(i)) if i < 16 => Some(t.ansi[i as usize].color()),
        c => c,
    };
    lines
        .iter()
        .map(|l| {
            let mut l = l.clone();
            for s in l.spans.iter_mut() {
                s.style.fg = map(s.style.fg);
                s.style.bg = map(s.style.bg);
            }
            l
        })
        .collect()
}

/// A line of text centered in `area`'s first row.
pub fn centered(text: Line<'static>, area: Rect, buf: &mut Buffer) {
    Paragraph::new(text).alignment(Alignment::Center).render(area, buf);
}
