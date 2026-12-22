//! Drawing pieces every layout uses, all in the theme's terms.

use super::model::{Level, Menu, MenuItem, SessionRow, State, WorktreeRow};
use super::mouse::{Act, Hits};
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
        .borders(if t.border().visible() { Borders::ALL } else { Borders::NONE })
        .border_set(t.border().set())
        .border_style(fg(t, border))
        .style(on(t, "fg", "surface"))
        .padding(Padding::horizontal(1));
    if !title.is_empty() {
        b = b.title(panel_title(t, title, icon, focused));
    }
    b
}

/// A panel's title: the icon, then the title.
pub fn panel_title(t: &Theme, title: &str, icon: &str, focused: bool) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    if !icon.is_empty() {
        spans.push(Span::styled(format!("{} ", t.glyph(icon)), fg(t, if focused { "accent" } else { "dim" })));
    }
    spans.push(Span::styled(t.title(title), fg(t, if focused { "fg" } else { "dim" }).add_modifier(Modifier::BOLD)));
    spans.push(Span::raw(" "));
    Line::from(spans)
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

/// What clicking each span of the key hints does: their hint.
pub fn hint_acts(hints: &[(String, String)]) -> Vec<Option<Act>> {
    hints.iter().flat_map(|(_, id)| [Some(Act::Key(id.clone())), Some(Act::Key(id.clone()))]).collect()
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
            l.style.fg = map(l.style.fg);
            l.style.bg = map(l.style.bg);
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

/// The command line over the bottom row, with what it could complete to
/// (`sel` is the one picked). The terminal's own cursor stands at its end.
#[allow(clippy::too_many_arguments)]
pub fn command_line(t: &Theme, text: &str, prompt: Option<&str>, sel: usize, area: Rect, buf: &mut Buffer, hits: &Hits, cursor: &std::cell::Cell<Option<(u16, u16)>>) {
    if area.height < 2 {
        return;
    }
    let row = Rect { y: area.bottom() - 1, height: 1, ..area };
    ratatui::widgets::Clear.render(row, buf);
    fill(buf, row, t, "bg");
    let lead = prompt.map_or(":".to_string(), |p| format!("{p} "));
    // The end of a long line stays in sight.
    let room = (row.width as usize).saturating_sub(lead.width() + 1);
    let mut shown_text = text.to_string();
    while shown_text.width() > room {
        shown_text.remove(0);
    }
    Line::from(vec![Span::styled(lead.clone(), fg(t, "accent").add_modifier(Modifier::BOLD)), Span::styled(shown_text.clone(), fg(t, "fg"))]).render(row, buf);
    cursor.set(Some((row.x + (lead.width() + shown_text.width()) as u16, row.y)));
    let word = text.split_whitespace().next().unwrap_or("");
    if text.contains(' ') || prompt.is_some() {
        return;
    }
    let found = crate::core::commands::complete(word);
    if found.is_empty() {
        return;
    }
    let sel = sel.min(found.len() - 1);
    // As many as fit above the line, scrolled to the picked one.
    let fit = (area.height.saturating_sub(3) as usize).clamp(1, 12);
    let top = (sel + 1).saturating_sub(fit);
    let shown: Vec<_> = found.iter().enumerate().skip(top).take(fit).collect();
    let alias_of = |s: &crate::core::commands::Spec| s.aliases.iter().find(|a| a.starts_with(word) && !s.name.starts_with(word)).map(|a| format!("({a})")).unwrap_or_default();
    // Measured on the whole list, so it keeps its size while it scrolls.
    let name_w = found.iter().map(|s| s.name.width()).max().unwrap_or(0) + 2;
    let alias_w = found.iter().map(|s| alias_of(s).width()).max().unwrap_or(0);
    let alias_w = if alias_w > 0 { alias_w + 2 } else { 0 };
    let text_w = found.iter().map(|s| s.summary.width()).max().unwrap_or(0);
    // Wide enough for the longest description, as the screen allows.
    let w = ((1 + name_w + alias_w + text_w + 1 + 2) as u16).min(area.width);
    let h = (shown.len() as u16 + 2).min(area.height - 1);
    let r = Rect { x: area.x, y: row.y - h, width: w, height: h };
    ratatui::widgets::Clear.render(r, buf);
    let more = if found.len() > fit { format!(" {}/{} ", sel + 1, found.len()) } else { String::new() };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(t.border().set())
        .border_style(fg(t, "border_focus"))
        .style(on(t, "fg", "raised"))
        .title_bottom(Line::from(Span::styled(more, fg(t, "faint"))).right_aligned());
    let inner = block.inner(r);
    block.render(r, buf);
    for (n, (_, s)) in shown.iter().enumerate().take(inner.height as usize) {
        hits.add(Rect { y: inner.y + n as u16, height: 1, ..inner }, Act::Complete(s.name.to_string()));
    }
    let room = (inner.width as usize).saturating_sub(1 + name_w + alias_w);
    let lines: Vec<Line> = shown
        .iter()
        .map(|(i, s)| {
            let picked = *i == sel;
            let st = if picked { on(t, "fg", "selection") } else { Style::default() };
            let mut about = s.summary.to_string();
            if about.width() > room {
                while about.width() + 1 > room && !about.is_empty() {
                    about.pop();
                }
                about.push('…');
            }
            Line::from(vec![
                Span::styled(format!(" {:<name_w$}", s.name), fg(t, if picked { "accent" } else { "fg" }).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{:<alias_w$}", alias_of(s)), fg(t, "faint")),
                Span::styled(about, fg(t, "dim")),
            ])
            .style(st)
        })
        .collect();
    Paragraph::new(lines).render(inner, buf);
}

/// A question in the middle of the screen.
pub fn modal(t: &Theme, m: &super::model::Modal, area: Rect, buf: &mut Buffer, secs: f64, hits: &Hits) {
    let w = (m.lines.iter().map(|l| l.width()).max().unwrap_or(20) as u16 + 8).clamp(30, area.width.saturating_sub(4).max(1));
    let h = (m.lines.len() as u16 + 6).min(area.height);
    let r = Rect { x: area.x + area.width.saturating_sub(w) / 2, y: area.y + area.height.saturating_sub(h) / 2, width: w.min(area.width), height: h };
    ratatui::widgets::Clear.render(r, buf);
    let blink = ((secs * 2.) as u64).is_multiple_of(2);
    let title = Line::from(vec![
        Span::styled(format!(" {} ", t.glyph("warn")), fg(t, "err")),
        Span::styled(format!("{} ", t.title(&m.title)), fg(t, "fg").add_modifier(Modifier::BOLD)),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(crate::theme::Border::Double.set())
        .border_style(fg(t, if blink { "err" } else { "accent" }))
        .style(on(t, "fg", "raised"))
        .padding(Padding::new(2, 2, 1, 0))
        .title(title);
    let inner = block.inner(r);
    block.render(r, buf);
    let mut lines = m.lines.clone();
    lines.push(Line::from(""));
    let mut answers = vec![];
    let mut acts = vec![];
    for (k, what, danger) in &m.answers {
        answers.push(Span::styled(format!(" {k} "), on(t, "bg", if *danger { "err" } else { "dim" }).add_modifier(Modifier::BOLD)));
        answers.push(Span::styled(format!(" {what} "), fg(t, if *danger { "err" } else { "dim" })));
        answers.push(Span::raw("   "));
        acts.extend([Some(Act::Answer(k.clone())), Some(Act::Answer(k.clone())), None]);
    }
    let answers = Line::from(answers);
    let y = inner.y + lines.len() as u16;
    if y < inner.bottom() {
        hits.spans(Rect { y, height: 1, ..inner }, &answers, &acts);
    }
    lines.push(answers);
    Paragraph::new(lines).render(inner, buf);
}

/// A menu: where it was opened, or in the middle as a picker. Clicking
/// beside it closes it.
pub fn menu(t: &Theme, mn: &Menu, area: Rect, buf: &mut Buffer, hits: &Hits) {
    hits.add(area, Act::Away);
    let sw = mn.items.iter().map(|i| i.swatch.len()).max().unwrap_or(0) * 2;
    // A tree's branch: its mark, open or not; a leaf at the top lines up
    // with the branches' names.
    let (open, shut) = if t.icons == crate::theme::Icons::Ascii { ("- ", "+ ") } else { ("▾ ", "▸ ") };
    let name = |it: &MenuItem| match it.fold {
        Some(true) => format!("{open}{}", it.label),
        Some(false) => format!("{shut}{}", it.label),
        None if mn.tree && it.depth == 0 => format!("  {}", it.label),
        None => it.label.clone(),
    };
    // A tree is as wide as all of it, open or not: it keeps its size.
    let every = if mn.tree { &mn.all } else { &mn.items };
    let label_w = every.iter().map(|i| if mn.tree { i.label.width() + 3 * i.depth as usize + 4 } else { i.label.width() }).max().unwrap_or(0);
    let detail_w = every.iter().map(|i| i.detail.width()).max().unwrap_or(0);
    let foot_w = mn.footer.iter().map(|l| l.width()).max().unwrap_or(0);
    let want_w = (label_w + detail_w + sw + 10).max(foot_w + 4).max(mn.title.width() + 8) as u16;
    let w = want_w.min(area.width.saturating_sub(2).max(1)).min(100);
    let foot_h = if mn.footer.is_empty() { 0 } else { mn.footer.len() as u16 + 1 };
    let h = (mn.items.len() as u16 + 2 + foot_h).min(area.height);
    let (x, y) = match mn.at {
        Some((x, y)) => (x.saturating_add(1).min(area.right().saturating_sub(w)), y.min(area.bottom().saturating_sub(h))),
        None => (area.x + area.width.saturating_sub(w) / 2, area.y + area.height.saturating_sub(h) / 2),
    };
    let r = Rect { x, y, width: w, height: h }.intersection(area);
    if r.width < 6 || r.height < 3 {
        return;
    }
    ratatui::widgets::Clear.render(r, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(t.border().set())
        .border_style(fg(t, "border_focus"))
        .style(on(t, "fg", "raised"))
        .title(Line::from(vec![Span::raw(" "), Span::styled(t.title(&mn.title), fg(t, "fg").add_modifier(Modifier::BOLD)), Span::raw(" ")]));
    let inner = block.inner(r);
    block.render(r, buf);
    let rows = inner.height.saturating_sub(foot_h) as usize;
    // A long list scrolls to keep the selected item in view.
    let first = mn.sel.saturating_sub(rows.saturating_sub(1));
    let lw = label_w.min((inner.width as usize).saturating_sub(4));
    for (row, (i, it)) in mn.items.iter().enumerate().skip(first).take(rows).enumerate() {
        let y = inner.y + row as u16;
        let line_area = Rect { y, height: 1, ..inner };
        let sel = i == mn.sel;
        let base = if sel { on(t, "fg", "selection") } else { Style::default() };
        let key = it.key.map(|k| format!(" {k} ")).unwrap_or_else(|| "   ".into());
        let mut v = vec![
            Span::styled(key, fg(t, "accent").add_modifier(Modifier::BOLD)),
            Span::styled(it.guide.clone(), fg(t, "faint")),
            Span::styled(format!("{:<w$}  ", cut(&name(it), lw.saturating_sub(it.guide.width())), w = lw.saturating_sub(it.guide.width())), fg(t, if it.danger { "err" } else if it.fold.is_some() && it.depth == 0 { "accent" } else { "fg" }).add_modifier(if sel || (it.fold.is_some() && it.depth == 0) { Modifier::BOLD } else { Modifier::empty() })),
        ];
        let used: usize = v.iter().map(|s| s.width()).sum();
        let room = (inner.width as usize).saturating_sub(used + sw + 1);
        v.push(Span::styled(format!("{:<room$}", cut(&it.detail, room)), fg(t, "dim")));
        for c in &it.swatch {
            v.push(Span::styled("██", Style::default().fg(c.color())));
        }
        buf.set_style(line_area, base);
        Line::from(v).style(base).render(line_area, buf);
        hits.add(line_area, Act::Item(i));
        if it.fold.is_some() {
            // The mark: a click opens or closes the branch.
            let x = inner.x + 3 + it.guide.width() as u16;
            hits.add(Rect { x, y, width: 2, height: 1 }, Act::Fold(i));
        }
    }
    if foot_h > 0 {
        let fy = inner.y + rows as u16 + 1;
        Paragraph::new(mn.footer.clone()).render(Rect { y: fy, height: inner.bottom().saturating_sub(fy), ..inner }.inner(ratatui::layout::Margin { horizontal: 1, vertical: 0 }), buf);
    }
}

/// A message in the bottom right corner, for a few seconds.
pub fn toast(t: &Theme, (level, text): (Level, &str), area: Rect, buf: &mut Buffer) {
    let (glyph, c) = match level {
        Level::Info => ("info", "info"),
        Level::Ok => ("ok", "ok"),
        Level::Warn => ("warn", "warn"),
        Level::Err => ("err", "err"),
    };
    let max = (area.width as usize).saturating_sub(8);
    if area.height < 4 || max < 10 {
        return;
    }
    let text = cut(text, max.min(90));
    let line = Line::from(vec![Span::styled(format!(" {} ", t.glyph(glyph)), on(t, "bg", c).add_modifier(Modifier::BOLD)), Span::styled(format!(" {text} "), on(t, "fg", "raised"))]);
    let w = line.width() as u16;
    let r = Rect { x: area.right().saturating_sub(w + 2), y: area.bottom() - 3, width: w, height: 1 };
    ratatui::widgets::Clear.render(r, buf);
    line.render(r, buf);
}
