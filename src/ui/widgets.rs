//! Drawing pieces every layout uses, all in the theme's terms.

use super::model::{Level, Menu, Model, SessionRow, State, WorktreeRow};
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
/// What clicking each span of [`hints`] does.
pub fn hint_acts(hints: &[(String, String)]) -> Vec<Option<Act>> {
    hints.iter().flat_map(|(k, _)| [Some(Act::Key(k.clone())), Some(Act::Key(k.clone()))]).collect()
}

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
    m.hits.add(inner, Act::Pane);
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

/// The editor pane: Neovim's screen. Here a made-up one (line numbers, the
/// cursor line, a status line); the app draws Neovim's own frame.
pub fn editor(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool, framed: bool) {
    let branch = m.sel_worktree.and_then(|i| m.worktrees.get(i)).map(|w| w.branch.clone()).or_else(|| m.selected_session().and_then(|s| s.branch.clone())).unwrap_or_else(|| m.branch.clone());
    let inner = if framed {
        let block = panel(t, &format!("Neovim · {branch} · {}", m.code_file), "neovim", focused);
        let inner = block.inner(area);
        block.render(area, buf);
        inner
    } else {
        area
    };
    if inner.height < 3 || inner.width < 8 {
        return;
    }
    m.hits.add(inner, Act::Pane);
    fill(buf, inner, t, "bg");
    let ansi = |i: usize| t.ansi[i].color();
    let rows = inner.height as usize - 2;
    let (cur_line, cur_col) = m.code_cursor;
    let code = ansi_lines(t, &m.code);
    for r in 0..rows {
        let y = inner.y + r as u16;
        let n = r + 1;
        let row = Rect { y, height: 1, ..inner };
        if n == cur_line {
            buf.set_style(row, Style::default().bg(t.c("raised").color()));
        }
        match code.get(r) {
            Some(line) => {
                let num = Span::styled(format!("{n:>4} "), if n == cur_line { fg(t, "accent2").add_modifier(Modifier::BOLD) } else { fg(t, "faint") });
                let mut spans = vec![num];
                spans.extend(line.spans.iter().cloned());
                Line::from(spans).render(row, buf);
            }
            None => {
                buf.set_string(inner.x, y, "~", Style::default().fg(ansi(4)));
            }
        }
    }
    // The cursor: a block on its cell.
    if cur_line >= 1 && cur_line <= rows {
        let (x, y) = (inner.x + 5 + cur_col as u16 - 1, inner.y + cur_line as u16 - 1);
        if let Some(c) = buf.cell_mut((x, y))
            && x < inner.right()
        {
            c.set_bg(t.c("fg").color()).set_fg(t.c("bg").color());
        }
    }
    // Status line and command line.
    let sy = inner.y + inner.height - 2;
    let status = Rect { y: sy, height: 1, ..inner };
    buf.set_style(status, on(t, "fg", "raised"));
    let left = Line::from(vec![
        Span::styled(" NORMAL ", on(t, "bg", "accent").add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {} {} ", t.glyph("branch"), branch), on(t, "info", "surface")),
        Span::styled(format!(" {}", m.code_file), on(t, "fg", "raised")),
    ]);
    left.render(status, buf);
    let right = format!("rust  utf-8  {cur_line}:{cur_col}  Top ");
    let rw = right.width() as u16;
    if status.width > rw + 40 {
        buf.set_string(status.right() - rw, sy, &right, on(t, "dim", "raised"));
    }
    let lines = m.code.len();
    let bytes: usize = m.code.iter().map(|l| l.width() + 1).sum();
    buf.set_string(inner.x, sy + 1, format!("\"{}\" {lines}L, {bytes}B", m.code_file), fg(t, "dim"));
}

/// The command line over the bottom row, with what it could complete to.
pub fn command_line(t: &Theme, text: &str, area: Rect, buf: &mut Buffer, hits: &Hits) {
    if area.height < 2 {
        return;
    }
    let row = Rect { y: area.bottom() - 1, height: 1, ..area };
    ratatui::widgets::Clear.render(row, buf);
    fill(buf, row, t, "bg");
    Line::from(vec![Span::styled(":", fg(t, "accent").add_modifier(Modifier::BOLD)), Span::styled(text.to_string(), fg(t, "fg")), Span::styled("█", fg(t, "accent"))]).render(row, buf);
    let word = text.split_whitespace().next().unwrap_or("");
    if text.contains(' ') {
        return;
    }
    let found = crate::core::commands::complete(word);
    let shown: Vec<_> = found.iter().take(8).collect();
    if shown.is_empty() {
        return;
    }
    let w = 78.min(area.width);
    let h = (shown.len() as u16 + 2).min(area.height - 1);
    let r = Rect { x: area.x, y: row.y - h, width: w, height: h };
    ratatui::widgets::Clear.render(r, buf);
    let block = Block::default().borders(Borders::ALL).border_set(t.border.set()).border_style(fg(t, "border_focus")).style(on(t, "fg", "raised"));
    let inner = block.inner(r);
    block.render(r, buf);
    for (i, s) in shown.iter().enumerate().take(inner.height as usize) {
        hits.add(Rect { y: inner.y + i as u16, height: 1, ..inner }, Act::Complete(s.name.to_string()));
    }
    let lines: Vec<Line> = shown
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let alias = s.aliases.iter().find(|a| a.starts_with(word) && !s.name.starts_with(word)).map(|a| format!(" ({a})")).unwrap_or_default();
            let st = if i == 0 { on(t, "fg", "selection") } else { Style::default() };
            Line::from(vec![
                Span::styled(format!(" {:<9}", s.name), fg(t, if i == 0 { "accent" } else { "fg" }).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{:<13}", alias), fg(t, "faint")),
                Span::styled(s.summary.to_string(), fg(t, "dim")),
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
    let label_w = mn.items.iter().map(|i| i.label.width()).max().unwrap_or(0);
    let detail_w = mn.items.iter().map(|i| i.detail.width()).max().unwrap_or(0);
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
        .border_set(t.border.set())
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
            Span::styled(format!("{:<lw$}  ", cut(&it.label, lw)), fg(t, if it.danger { "err" } else { "fg" }).add_modifier(if sel { Modifier::BOLD } else { Modifier::empty() })),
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
