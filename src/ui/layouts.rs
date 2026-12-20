//! The four layouts. Each arranges the same pieces its own way; a theme
//! names the one it was made for, and the config can pick another.
//!
//! - `orbit`: the base — a sidebar with Orbit, sessions and worktrees, the
//!   agent's terminal beside it.
//! - `cockpit`: a mission-control desk — banner and gauges on top, crew,
//!   channel and telemetry columns, a teletype at the bottom.
//! - `arcade`: a cabinet — player cards across the top, the stage below,
//!   a world map of worktrees, "press start".
//! - `zen`: one pane — the terminal, a tab line and a status line.

use super::canvas;
use super::model::{Level, Model, State, Tab};
use super::mouse::{self, Act};
use super::widgets::{self, cut, fg, fill, on, panel, session_lines, state_mark, worktree_line};
use crate::core::diagram::Pick;
use crate::theme::{Icons, TabAlign, TabLook, TabPos, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

pub fn draw(t: &Theme, layout: &str, m: &Model, area: Rect, buf: &mut Buffer) {
    m.hits.clear();
    fill(buf, area, t, "bg");
    // A theme can take the tabs out of the layout and put them on a bar of
    // their own; the layout then gets the rest.
    let (area_for_layout, bar) = tab_bar_area(t, area);
    let full = area;
    let area = area_for_layout;
    match layout {
        "cockpit" => cockpit(t, m, area, buf),
        "arcade" => arcade(t, m, area, buf),
        "zen" => zen(t, m, area, buf),
        _ => orbit(t, m, area, buf),
    }
    if let Some(bar) = bar {
        tab_bar(t, m, bar, buf);
    }
    let area = full;
    if let Some(text) = &m.cmdline {
        widgets::command_line(t, text, area, buf, &m.hits);
    }
    if let Some(mn) = &m.menu {
        widgets::menu(t, mn, area, buf, &m.hits);
    }
    if let Some(q) = &m.modal {
        widgets::modal(t, q, area, buf, m.secs, &m.hits);
    }
    if let Some((level, text, until)) = &m.toast
        && m.secs < *until
    {
        widgets::toast(t, (*level, text), area, buf);
    }
    mouse::paint_hover(t, &m.hits, buf);
}

// ---- shared pieces --------------------------------------------------------------

const TABS: [(Tab, &str, &str, &str); 4] = [
    (Tab::Sessions, "sessions", "Sessions", "session"),
    (Tab::Code, "code", "Code", "code"),
    (Tab::Diagrams, "diagrams", "Diagrams", "diagram"),
    (Tab::Screens, "screens", "Screens", "screen"),
];

/// The tabs in the theme's order: the tab, its name, its icon.
fn tabs_of(t: &Theme) -> Vec<(Tab, String, &'static str)> {
    t.tabs
        .order
        .iter()
        .filter_map(|id| TABS.iter().find(|(_, i, _, _)| i == id))
        .map(|(tab, id, name, icon)| (*tab, t.tabs.labels.get(*id).cloned().unwrap_or_else(|| name.to_string()), *icon))
        .collect()
}

/// The tabs in the order the theme shows them: `1`–`4` and Tab follow it.
pub fn tab_order(t: &Theme) -> Vec<Tab> {
    tabs_of(t).into_iter().map(|(tab, _, _)| tab).collect()
}

/// One tab's text: number, icon, name, as the theme and layout want.
fn tab_label(t: &Theme, i: usize, name: &str, icon: &str, numbered: bool) -> String {
    let num = if t.tabs.numbers.unwrap_or(numbered) { format!("{}:", i + 1) } else { String::new() };
    let icon = if t.tabs.icons.unwrap_or(!numbered) { format!("{} ", t.glyph(icon)) } else { String::new() };
    format!("{num}{icon}{}", t.title(name))
}

/// The open tab's style, and the others'.
fn tab_styles(t: &Theme) -> (Style, Style) {
    match t.tabs.look {
        TabLook::Block => (on(t, "bg", "accent").add_modifier(Modifier::BOLD), fg(t, "dim")),
        TabLook::Underline => (fg(t, "accent").add_modifier(Modifier::BOLD | Modifier::UNDERLINED), fg(t, "dim")),
        TabLook::Brackets => (fg(t, "accent").add_modifier(Modifier::BOLD), fg(t, "dim")),
    }
}

/// The tabs, and what clicking each span does.
fn tab_spans(t: &Theme, m: &Model, numbered: bool) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let (mut v, mut acts) = (vec![], vec![]);
    let (open, rest) = tab_styles(t);
    for (i, (tab, name, icon)) in tabs_of(t).into_iter().enumerate() {
        let active = m.tab == tab;
        let text = tab_label(t, i, &name, icon, numbered);
        let label = match (t.tabs.look, active) {
            (TabLook::Brackets, true) => format!("[{text}]"),
            _ => format!(" {text} "),
        };
        v.push(Span::styled(label, if active { open } else { rest }));
        v.push(Span::raw(" "));
        acts.extend([Some(Act::Tab(tab)), None]);
    }
    (v, acts)
}

/// The layout draws its own tabs (the theme did not move them).
fn layout_tabs(t: &Theme) -> bool {
    t.tabs.position == TabPos::Layout
}

/// The column width of a tab bar at the side.
fn side_bar_width(t: &Theme) -> u16 {
    let widest = tabs_of(t).iter().enumerate().map(|(i, (_, name, icon))| tab_label(t, i, name, icon, false).width()).max().unwrap_or(4);
    (widest as u16 + 4).clamp(5, 24)
}

/// Where the theme's own tab bar goes, and what is left for the layout.
fn tab_bar_area(t: &Theme, area: Rect) -> (Rect, Option<Rect>) {
    match t.tabs.position {
        TabPos::Top if area.height >= 6 => (Rect { y: area.y + 1, height: area.height - 1, ..area }, Some(Rect { height: 1, ..area })),
        TabPos::Bottom if area.height >= 6 => (Rect { height: area.height - 1, ..area }, Some(Rect { y: area.bottom() - 1, height: 1, ..area })),
        TabPos::Left | TabPos::Right => {
            let w = side_bar_width(t);
            if area.width < w + 30 || area.height < 6 {
                return (area, None);
            }
            let bar = Rect { x: if t.tabs.position == TabPos::Left { area.x } else { area.right() - w }, width: w, ..area };
            let rest = Rect { x: if t.tabs.position == TabPos::Left { area.x + w } else { area.x }, width: area.width - w, ..area };
            (rest, Some(bar))
        }
        _ => (area, None),
    }
}

/// The theme's tab bar: a row (top, bottom) or a column (left, right).
fn tab_bar(t: &Theme, m: &Model, bar: Rect, buf: &mut Buffer) {
    fill(buf, bar, t, "surface");
    let align = t.tabs.align;
    if bar.height == 1 {
        let (spans, acts) = tab_spans(t, m, false);
        let line = Line::from(spans);
        let w = (line.width() as u16).min(bar.width);
        let x = match align.unwrap_or(TabAlign::Center) {
            TabAlign::Start => bar.x + 1,
            TabAlign::Center => bar.x + (bar.width - w) / 2,
            TabAlign::End => bar.right().saturating_sub(w + 1),
        };
        let r = Rect { x, width: w, ..bar }.intersection(bar);
        m.hits.spans(r, &line, &acts);
        line.render(r, buf);
        return;
    }
    // A column: a tab every other row, a rule on the side facing the layout.
    let left = t.tabs.position == TabPos::Left;
    let rule_x = if left { bar.right() - 1 } else { bar.x };
    for y in bar.top()..bar.bottom() {
        if let Some(c) = buf.cell_mut((rule_x, y)) {
            c.set_symbol(if t.icons == Icons::Ascii { "|" } else { "│" }).set_fg(t.c("border").color());
        }
    }
    let inner = Rect { x: if left { bar.x } else { bar.x + 1 }, width: bar.width - 1, ..bar };
    let tabs = tabs_of(t);
    let step: u16 = if inner.height > tabs.len() as u16 * 2 { 2 } else { 1 };
    let used = tabs.len() as u16 * step;
    let top = match align.unwrap_or(TabAlign::Start) {
        TabAlign::Start => inner.y + 1,
        TabAlign::Center => inner.y + inner.height.saturating_sub(used) / 2,
        TabAlign::End => inner.bottom().saturating_sub(used),
    };
    let (open, rest) = tab_styles(t);
    for (i, (tab, name, icon)) in tabs.iter().enumerate() {
        let y = top + i as u16 * step;
        if y >= inner.bottom() {
            break;
        }
        let row = Rect { y, height: 1, ..inner };
        let active = m.tab == *tab;
        let text = tab_label(t, i, name, icon, false);
        let w = row.width as usize;
        let label = match (t.tabs.look, active) {
            (TabLook::Brackets, true) => cut(&format!("[{text}]"), w),
            _ => cut(&format!(" {text}"), w),
        };
        if active && t.tabs.look == TabLook::Block {
            buf.set_style(row, open);
        }
        let style = if active { if t.tabs.look == TabLook::Underline { open.remove_modifier(Modifier::UNDERLINED) } else { open } } else { rest };
        buf.set_stringn(row.x, y, format!("{label:<w$}"), w, style);
        if active && t.tabs.look == TabLook::Underline {
            // A bar on the outer edge marks the open tab in a column.
            let x = if left { row.x } else { row.right() - 1 };
            if let Some(c) = buf.cell_mut((x, y)) {
                c.set_symbol(if t.icons == Icons::Ascii { "|" } else { "▌" }).set_fg(t.c("accent").color());
            }
        }
        m.hits.add(row, Act::Tab(*tab));
    }
}

/// Tabs drawn right-aligned in `row`, if they fit beside `keep` columns.
fn tabs_right(t: &Theme, m: &Model, row: Rect, keep: u16, numbered: bool, buf: &mut Buffer) {
    if !layout_tabs(t) {
        return;
    }
    let (spans, acts) = tab_spans(t, m, numbered);
    let line = Line::from(spans);
    let w = line.width() as u16;
    if row.height > 0 && row.width > w + keep {
        let r = Rect { x: row.right() - w - 1, width: w, ..row };
        m.hits.spans(r, &line, &acts);
        line.render(r, buf);
    }
}

/// What the main area shows for the tab.
fn main_view(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    match m.tab {
        Tab::Sessions => widgets::terminal(t, m, area, buf, focused),
        Tab::Code => widgets::editor(t, m, area, buf, focused, true),
        Tab::Diagrams => diagram_view(t, m, area, buf, focused),
        Tab::Screens => screens_view(t, m, area, buf, focused),
    }
}

fn sessions_panel(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    let title = format!("Sessions {}", m.sessions.len());
    let block = panel(t, &title, "session", focused);
    let inner = block.inner(area);
    block.render(area, buf);
    let mut lines = vec![];
    for (i, s) in m.sessions.iter().enumerate() {
        lines.extend(session_lines(t, s, inner.width, i == m.selected, m.secs));
        rows_hit(m, inner, i as u16 * 2, 2, Act::Session(i));
    }
    Paragraph::new(lines).render(inner, buf);
}

/// Rows `from..from + n` of `area` (as far as they are in it) do `act`.
fn rows_hit(m: &Model, area: Rect, from: u16, n: u16, act: Act) {
    let y = area.y.saturating_add(from);
    if y < area.bottom() {
        m.hits.add(Rect { y, height: n.min(area.bottom() - y), ..area }, act);
    }
}

fn worktrees_panel(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let block = panel(t, "Worktrees", "worktree", false);
    let inner = block.inner(area);
    block.render(area, buf);
    let mut lines = worktree_lines(t, m, inner);
    if !m.radar.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("radar")), fg(t, "accent")), Span::styled(t.title("Radar"), fg(t, "dim").add_modifier(Modifier::BOLD))]));
        radar_rows(t, m, inner, &mut lines);
    }
    Paragraph::new(lines).render(inner, buf);
}

/// A line per worktree, each one clickable; the picked one stands out.
fn worktree_lines(t: &Theme, m: &Model, area: Rect) -> Vec<Line<'static>> {
    m.worktrees
        .iter()
        .enumerate()
        .map(|(i, w)| {
            rows_hit(m, area, i as u16, 1, Act::Worktree(i));
            let l = worktree_line(t, w);
            if m.sel_worktree == Some(i) { l.style(on(t, "fg", "selection")) } else { l }
        })
        .collect()
}

/// The radar's lines after `lines`, each pair clickable.
fn radar_rows(t: &Theme, m: &Model, area: Rect, lines: &mut Vec<Line<'static>>) {
    for (i, r) in m.radar.iter().enumerate() {
        rows_hit(m, area, lines.len() as u16, 2, Act::Radar(i));
        lines.extend(radar_lines(t, r, area.width));
    }
}

fn radar_lines(t: &Theme, r: &super::model::RadarRow, width: u16) -> Vec<Line<'static>> {
    let c = if r.conflict { "err" } else { "warn" };
    let what = if r.conflict { "conflict" } else { "overlap" };
    vec![
        Line::from(vec![Span::styled(format!("{} ", t.glyph(if r.conflict { "err" } else { "warn" })), fg(t, c)), Span::styled(format!("{} {} {}", r.a, if t.icons == Icons::Ascii { "<>" } else { "⇄" }, r.b), fg(t, "fg"))]),
        Line::from(vec![Span::raw("  "), Span::styled(cut(&r.file, (width as usize).saturating_sub(12)), fg(t, "dim")), Span::styled(format!(" {what}"), fg(t, c))]),
    ]
}

fn diagrams_panel(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    let block = panel(t, "Diagrams", "diagram", focused);
    let inner = block.inner(area);
    block.render(area, buf);
    let mut lines = vec![];
    for (i, (name, tag)) in m.diagrams.iter().enumerate() {
        let sel = i == m.sel_diagram;
        rows_hit(m, inner, i as u16, 1, Act::Diagram(i));
        let pad = (inner.width as usize).saturating_sub(name.width() + tag.width() + 4);
        lines.push(
            Line::from(vec![
                Span::styled(format!("{} ", t.glyph("diagram")), fg(t, if sel { "accent" } else { "dim" })),
                Span::styled(name.clone(), if sel { fg(t, "fg").add_modifier(Modifier::BOLD) } else { fg(t, "fg") }),
                Span::raw(" ".repeat(pad)),
                Span::styled(format!("{tag} "), fg(t, "faint")),
            ])
            .style(if sel { on(t, "fg", "selection") } else { Style::default() }),
        );
    }
    lines.push(Line::from(""));
    rows_hit(m, inner, lines.len() as u16, 1, Act::Run("diagram".into()));
    lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("plus")), fg(t, "ok")), Span::styled("New diagram", fg(t, "dim")), Span::styled("  :diagram", fg(t, "faint"))]));
    Paragraph::new(lines).render(inner, buf);
}

/// The open diagram: canvas, and an inspector for what is picked.
fn diagram_view(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    let Some(doc) = &m.doc else { return };
    let title = format!("{} · {}", doc.d.title, cosmo_core::i18n::t(&doc.kind().key()));
    let block = panel(t, &title, "diagram", focused);
    let inner = block.inner(area);
    block.render(area, buf);
    let [canvas_area, side] = if inner.width > 90 { Layout::horizontal([Constraint::Min(0), Constraint::Length(28)]).areas(inner) } else { [inner, Rect::default()] };
    let canvas_area = Rect { x: canvas_area.x.saturating_sub(1), width: canvas_area.width + 1, ..canvas_area };
    canvas::draw(t, doc, canvas_area, buf, m.secs);
    m.canvas.set(canvas_area);
    m.hits.add(canvas_area, Act::Canvas);
    if side.width == 0 {
        return;
    }
    fill(buf, side, t, "surface");
    let mut lines = vec![Line::styled(t.title("Inspector"), fg(t, "dim").add_modifier(Modifier::BOLD)), Line::from("")];
    let kv = |k: &str, v: String| Line::from(vec![Span::styled(format!("{k:<7}"), fg(t, "faint")), Span::styled(v, fg(t, "fg"))]);
    match &doc.pick {
        Pick::Node(id) => {
            if let Some(n) = doc.d.node(id) {
                lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("node")), fg(t, "accent")), Span::styled(n.label.clone(), fg(t, "fg").add_modifier(Modifier::BOLD))]));
                lines.push(kv("type", n.node_type.clone()));
                lines.push(kv("id", n.id.clone()));
                if let Some(p) = n.position {
                    lines.push(kv("at", format!("{:.0}, {:.0}", p.x, p.y)));
                }
                let (ins, outs) = (doc.d.edges.iter().filter(|e| e.target == n.id).count(), doc.d.edges.iter().filter(|e| e.source == n.id).count());
                lines.push(kv("edges", format!("{ins} in · {outs} out")));
            }
        }
        Pick::Edge(id) => {
            if let Some(e) = doc.d.edge(id) {
                lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("edge")), fg(t, "accent")), Span::styled(format!("{} → {}", e.source, e.target), fg(t, "fg").add_modifier(Modifier::BOLD))]));
                lines.push(kv("type", e.edge_type.clone()));
            }
        }
        Pick::None => lines.push(Line::styled("Nothing picked", fg(t, "faint"))),
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(t.title("Add"), fg(t, "dim").add_modifier(Modifier::BOLD)));
    let text_area = side.inner(Margin { horizontal: 1, vertical: 0 });
    for ty in doc.node_types().iter().take(6) {
        rows_hit(m, text_area, lines.len() as u16, 1, Act::AddNode(ty.to_string()));
        lines.push(Line::from(vec![Span::styled(format!("{} ", t.glyph("plus")), fg(t, "ok")), Span::styled(cosmo_core::diagrams::size::type_name(ty).to_string(), fg(t, "dim"))]));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(t.title("Mouse"), fg(t, "dim").add_modifier(Modifier::BOLD)));
    lines.push(Line::styled("drag a box to move it", fg(t, "faint")));
    lines.push(Line::styled("right click: its menu", fg(t, "faint")));
    lines.push(Line::styled("scroll to zoom", fg(t, "faint")));
    Paragraph::new(lines).render(text_area, buf);
}

fn screens_view(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer, focused: bool) {
    let block = panel(t, "Screens", "screen", focused);
    let inner = block.inner(area);
    block.render(area, buf);
    let mut lines = vec![Line::styled("Screens open in your browser.", fg(t, "dim")), Line::from("")];
    for (i, (name, title)) in m.screens.iter().enumerate() {
        let sel = i == m.sel_screen;
        rows_hit(m, inner, i as u16 + 2, 1, Act::Screen(i));
        if sel {
            // The open button, after the name columns.
            let x = inner.x + 3 + 24 + 12;
            if x + 10 <= inner.right() {
                m.hits.add(Rect { x, y: inner.y + i as u16 + 2, width: 10.min(inner.right() - x), height: 1 }, Act::Run(format!("screen {name}")));
            }
        }
        lines.push(
            Line::from(vec![
                Span::styled(format!(" {} ", t.glyph("screen")), fg(t, if sel { "accent" } else { "dim" })),
                Span::styled(format!("{title:<24}"), if sel { fg(t, "fg").add_modifier(Modifier::BOLD) } else { fg(t, "fg") }),
                Span::styled(format!("{name:<12}"), fg(t, "faint")),
                Span::styled(if sel { format!("{} open  enter", t.glyph("browser")) } else { String::new() }, fg(t, "accent")),
            ])
            .style(if sel { on(t, "fg", "selection") } else { Style::default() }),
        );
    }
    Paragraph::new(lines).render(inner, buf);
}

/// Mode badge, key hints, and the selected session's context on the right.
fn status_line(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    fill(buf, area, t, "surface");
    let mut v = vec![Span::styled(format!(" {} ", m.mode), on(t, "bg", "accent").add_modifier(Modifier::BOLD)), Span::raw(" ")];
    v.extend(widgets::hints(t, &m.hints).spans);
    let mut acts = vec![None, None];
    acts.extend(widgets::hint_acts(&m.hints));
    let line = Line::from(v);
    m.hits.spans(area, &line, &acts);
    line.render(area, buf);
    if let Some(s) = m.selected_session()
        && let Some(ctx) = s.context
        && m.tab == Tab::Sessions
    {
        let mut r = vec![Span::styled(format!("{} context ", t.glyph("cpu")), fg(t, "dim"))];
        r.extend(widgets::meter(t, ctx, 12, if ctx > 0.75 { "warn" } else { "accent" }));
        r.push(Span::styled(format!(" {:>3.0}% ", ctx * 100.), fg(t, "fg")));
        let line = Line::from(r);
        let w = line.width() as u16;
        if area.width > w + 60 {
            line.render(Rect { x: area.right() - w, width: w, ..area }, buf);
        }
    }
}

// ---- orbit --------------------------------------------------------------------

fn orbit(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let [top, body, status] = Layout::vertical([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).areas(area);
    // Top bar: where you are, the tabs, what needs you.
    fill(buf, top, t, "surface");
    let left = widgets::segments(t, &[(format!("{} cosmo", t.glyph("planet")), "bg", "accent"), (format!("{} {}", t.glyph("folder"), m.workspace), "fg", "raised"), (format!("{} {}", t.glyph("branch"), m.branch), "info", "surface")]);
    left.render(top, buf);
    let (spans, acts) = tab_spans(t, m, false);
    let tabs = Line::from(spans);
    let tw = tabs.width() as u16;
    if top.width > tw + 70 && layout_tabs(t) {
        let r = Rect { x: top.x + (top.width - tw) / 2, width: tw, ..top };
        m.hits.spans(r, &tabs, &acts);
        tabs.render(r, buf);
    }
    let right = Line::from(vec![
        state_mark(t, State::Working, m.secs),
        Span::styled(format!(" {}  ", m.working()), fg(t, "fg")),
        Span::styled(format!("{} {}  ", t.glyph("waiting"), m.needs_you()), fg(t, if m.needs_you() > 0 { "warn" } else { "dim" })),
        Span::styled(format!("{} ", m.clock), fg(t, "dim")),
    ]);
    let rw = right.width() as u16;
    right.render(Rect { x: top.right().saturating_sub(rw), width: rw, ..top }, buf);

    let side_w = if body.width >= 110 { 38 } else { 32 };
    let [side, main] = Layout::horizontal([Constraint::Length(side_w), Constraint::Min(0)]).areas(body);
    let mascot_h = if side.height >= 34 && t.art("mascot").is_some() { 13 } else { 0 };
    let [mascot, list, trees] = Layout::vertical([Constraint::Length(mascot_h), Constraint::Min(8), Constraint::Length(if side.height >= 26 { 13 } else { 0 })]).areas(side);
    if mascot_h > 0 {
        let art_area = Rect { height: mascot_h - 2, ..mascot };
        widgets::art(t, "mascot", art_area, buf, m.secs);
        // Orbit says what is going on.
        let say = match (m.needs_you(), m.working()) {
            (0, 0) => "All quiet in orbit.".to_string(),
            (0, w) => format!("{w} agent{} at work.", if w == 1 { "" } else { "s" }),
            (n, _) => format!("{n} session{} need{} you!", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "" }),
        };
        let bubble = Line::from(vec![Span::styled("╰─ ", fg(t, "faint")), Span::styled(say, fg(t, if m.needs_you() > 0 { "warn" } else { "dim" }).add_modifier(Modifier::ITALIC))]);
        widgets::centered(bubble, Rect { y: mascot.bottom() - 2, height: 1, ..mascot }, buf);
    }
    match m.tab {
        Tab::Diagrams => diagrams_panel(t, m, list, buf, false),
        _ => sessions_panel(t, m, list, buf, false),
    }
    if trees.height > 0 {
        worktrees_panel(t, m, trees, buf);
    }
    main_view(t, m, main, buf, true);
    status_line(t, m, status, buf);
}

// ---- cockpit ----------------------------------------------------------------------

fn cockpit(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let [header, body, ticker, status] = Layout::vertical([Constraint::Length(6), Constraint::Min(0), Constraint::Length(1), Constraint::Length(1)]).areas(area);
    // Header: badge, banner, mission and gauges.
    let hb = Block::default().borders(Borders::ALL).border_set(t.border.set()).border_style(fg(t, "border")).style(on(t, "fg", "surface"));
    let hi = hb.inner(header);
    hb.render(header, buf);
    tabs_right(t, m, Rect { height: 1.min(header.height), ..header }, 20, false, buf);
    let [badge, banner, info] = Layout::horizontal([Constraint::Length(12), Constraint::Length(44), Constraint::Min(0)]).areas(hi);
    widgets::art(t, "badge", badge.inner(Margin { horizontal: 1, vertical: 0 }), buf, m.secs);
    widgets::banner(t, &m.workspace, Rect { y: banner.y + 1, height: 3, ..banner }, buf, m.secs);
    let gauge = |label: &str, n: usize, of: usize, c: &str| {
        let mut v = vec![Span::styled(format!("{:<10}", t.title(label)), fg(t, "dim"))];
        v.extend(widgets::meter(t, if of == 0 { 0. } else { n as f32 / of as f32 }, 10, c));
        v.push(Span::styled(format!(" {n:>2}/{of:<2}  "), fg(t, "fg")));
        v
    };
    let total = m.sessions.len();
    let live = m.sessions.iter().filter(|s| s.state.live()).count();
    let mut row1 = gauge("working", m.working(), total, "accent2");
    row1.extend(gauge("needs you", m.needs_you(), total, "accent"));
    let mut row2 = gauge("live", live, total, "ok");
    row2.extend(gauge("radar", m.radar.iter().filter(|r| r.conflict).count(), m.radar.len(), "err"));
    let mission = Line::from(vec![
        Span::styled(t.title("mission "), fg(t, "dim")),
        Span::styled(t.title(&m.workspace), fg(t, "accent2").add_modifier(Modifier::BOLD)),
        Span::styled(format!("   {} ", t.glyph("branch")), fg(t, "dim")),
        Span::styled(m.branch.clone(), fg(t, "fg")),
        Span::styled(format!("   T+ {}:{:02}", m.clock, (m.secs as u64) % 60), fg(t, "accent2")),
    ]);
    Paragraph::new(vec![mission, Line::from(""), Line::from(row1), Line::from(row2)]).render(info.inner(Margin { horizontal: 1, vertical: 0 }), buf);

    let crew_w = if body.width >= 120 { 34 } else { 28 };
    let tele_w = if body.width >= 120 { 36 } else { 0 };
    let [crew, channel, tele] = Layout::horizontal([Constraint::Length(crew_w), Constraint::Min(0), Constraint::Length(tele_w)]).areas(body);
    // Crew: numbered seats with their context gauge.
    match m.tab {
        Tab::Diagrams => diagrams_panel(t, m, crew, buf, false),
        _ => {
            let block = panel(t, "Crew", "agent", false);
            let inner = block.inner(crew);
            block.render(crew, buf);
            let mut lines = vec![];
            for (i, s) in m.sessions.iter().enumerate() {
                let sel = i == m.selected;
                rows_hit(m, inner, i as u16 * 4, 3, Act::Session(i));
                let st = if sel { on(t, "fg", "selection") } else { Style::default() };
                lines.push(
                    Line::from(vec![
                        Span::styled(format!("{:02} ", i + 1), fg(t, if sel { "accent2" } else { "faint" }).add_modifier(Modifier::BOLD)),
                        state_mark(t, s.state, m.secs),
                        Span::raw(" "),
                        Span::styled(cut(&t.title(&s.title), (inner.width as usize).saturating_sub(6)), fg(t, "fg").add_modifier(if sel { Modifier::BOLD } else { Modifier::empty() })),
                    ])
                    .style(st),
                );
                let w = inner.width as usize;
                lines.push(Line::from(vec![Span::styled(format!("   {}", cut(&t.title(&s.agent), w.saturating_sub(16))), fg(t, "dim")), Span::styled(" · ", fg(t, "faint")), Span::styled(t.title(s.state.label()), fg(t, s.state.look().1))]).style(st));
                let ctx = s.context.unwrap_or(0.);
                let mut g = vec![Span::styled("   ctx ".to_uppercase(), fg(t, "faint"))];
                g.extend(widgets::meter(t, ctx, w.saturating_sub(14).min(14), if ctx > 0.75 { "warn" } else { "accent" }));
                g.push(Span::styled(format!(" {:>3.0}%", ctx * 100.), fg(t, "dim")));
                lines.push(Line::from(g).style(st));
                lines.push(Line::from(""));
            }
            Paragraph::new(lines).render(inner, buf);
        }
    }
    let ch = Rect { x: channel.x, width: channel.width, ..channel };
    if m.tab == Tab::Sessions {
        let n = m.selected + 1;
        let s = m.selected_session();
        let title = format!("Channel {n:02} · {}", s.map(|s| s.agent.as_str()).unwrap_or(""));
        let block = panel(t, &title, "terminal", true);
        let inner = block.inner(ch);
        block.render(ch, buf);
        fill(buf, inner, t, "bg");
        m.hits.add(inner, Act::Pane);
        Paragraph::new(widgets::ansi_lines(t, &m.term)).render(inner.inner(Margin { horizontal: 1, vertical: 0 }), buf);
    } else {
        main_view(t, m, ch, buf, true);
    }
    if tele.width > 0 {
        let [trees, art] = Layout::vertical([Constraint::Min(10), Constraint::Length(if tele.height > 30 { 14 } else { 0 })]).areas(tele);
        let block = panel(t, "Telemetry", "radar", false);
        let inner = block.inner(trees);
        block.render(trees, buf);
        let mut lines = worktree_lines(t, m, inner);
        lines.push(Line::from(""));
        lines.push(Line::styled(t.title("Alerts"), fg(t, "accent").add_modifier(Modifier::BOLD)));
        radar_rows(t, m, inner, &mut lines);
        Paragraph::new(lines).render(inner, buf);
        if art.height > 0 {
            let block = panel(t, "Orbit track", "planet", false);
            let inner = block.inner(art);
            block.render(art, buf);
            widgets::art(t, "mascot", inner, buf, m.secs);
        }
    }
    // Teletype: the notices, scrolling.
    fill(buf, ticker, t, "accent");
    let text: String = m.notices.iter().map(|(_, s)| format!("  {}  {}", t.glyph("star"), t.title(s))).collect();
    let shift = (m.secs * 8.) as usize % text.chars().count().max(1);
    let looped: String = text.chars().chain(text.chars()).skip(shift).take(ticker.width as usize).collect();
    Line::from(vec![Span::styled(looped, on(t, "fg", "accent").add_modifier(Modifier::BOLD))]).render(ticker, buf);
    status_line(t, m, status, buf);
}

// ---- arcade -------------------------------------------------------------------------

fn arcade(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let [head, cards, body, foot] = Layout::vertical([Constraint::Length(4), Constraint::Length(if m.tab == Tab::Sessions { 7 } else { 0 }), Constraint::Min(0), Constraint::Length(1)]).areas(area);
    // Banner and the scores.
    widgets::banner(t, &m.workspace, Rect { x: head.x + 2, y: head.y + 1, width: 40, height: 3 }, buf, m.secs);
    let total_turns: u32 = m.sessions.iter().map(|s| s.turns).sum();
    let score = |label: &str, v: String, c: &str| vec![Span::styled(format!("{label} "), fg(t, "dim")), Span::styled(format!("{v}   "), fg(t, c).add_modifier(Modifier::BOLD))];
    let mut sc = score("1UP", format!("{:06}", total_turns * 100), "accent");
    sc.extend(score("STAGE", t.title(&m.workspace), "accent2"));
    sc.extend(score("CREDITS", format!("{:02}", m.sessions.iter().filter(|s| s.state.live()).count()), "warn"));
    let line = Line::from(sc);
    let w = line.width() as u16;
    line.render(Rect { x: head.right().saturating_sub(w + 1), y: head.y + 1, width: w, height: 1 }, buf);
    if head.height > 2 {
        tabs_right(t, m, Rect { y: head.y + 2, height: 1, ..head }, 0, true, buf);
    }

    // Player select: one card per session.
    if cards.height > 0 {
        let n = m.sessions.len().max(1) as u16;
        let cw = (cards.width.saturating_sub(2) / n).clamp(20, 30);
        for (i, s) in m.sessions.iter().enumerate() {
            let x = cards.x + 1 + i as u16 * cw;
            if x + cw > cards.right() {
                break;
            }
            let r = Rect { x, y: cards.y, width: cw - 1, height: cards.height };
            m.hits.add(r, Act::Session(i));
            let sel = i == m.selected;
            let blink = ((m.secs * 2.) as u64).is_multiple_of(2);
            let border = if sel && blink { "accent" } else if sel { "accent2" } else { "border" };
            let b = Block::default().borders(Borders::ALL).border_set(t.border.set()).border_style(fg(t, border)).style(on(t, "fg", if sel { "raised" } else { "surface" }));
            let inner = b.inner(r).inner(Margin { horizontal: 1, vertical: 0 });
            b.render(r, buf);
            let hp = 1. - s.context.unwrap_or(0.);
            let mut bar = vec![Span::styled("HP ", fg(t, "dim"))];
            bar.extend(widgets::meter(t, hp, (inner.width as usize).saturating_sub(4).min(12), if hp < 0.3 { "err" } else { "ok" }));
            let lines = vec![
                Line::from(vec![Span::styled(format!("P{} ", i + 1), fg(t, "accent").add_modifier(Modifier::BOLD)), state_mark(t, s.state, m.secs), Span::styled(format!(" {}", t.title(s.state.label())), fg(t, s.state.look().1))]),
                Line::styled(cut(&s.title, inner.width as usize), fg(t, "fg").add_modifier(Modifier::BOLD)),
                Line::styled(cut(&t.title(&s.agent), inner.width as usize), fg(t, "accent2")),
                Line::from(bar),
                Line::from(vec![Span::styled("SCORE ", fg(t, "dim")), Span::styled(format!("{:04}", s.turns * 100), fg(t, "warn"))]),
            ];
            Paragraph::new(lines).render(inner, buf);
        }
    }

    let map_w = if body.width >= 120 { 36 } else { 0 };
    let [stage, map] = Layout::horizontal([Constraint::Min(0), Constraint::Length(map_w)]).areas(body);
    if m.tab == Tab::Sessions {
        let s = m.selected_session();
        let title = format!("Stage {}-1 · {}", m.selected + 1, s.map(|s| s.title.as_str()).unwrap_or(""));
        let block = panel(t, &title, "rocket", true);
        let inner = block.inner(stage);
        block.render(stage, buf);
        fill(buf, inner, t, "bg");
        m.hits.add(inner, Act::Pane);
        Paragraph::new(widgets::ansi_lines(t, &m.term)).render(inner.inner(Margin { horizontal: 1, vertical: 0 }), buf);
    } else {
        let [list, rest] = Layout::horizontal([Constraint::Length(if m.tab == Tab::Diagrams { 30 } else { 0 }), Constraint::Min(0)]).areas(stage);
        if list.width > 0 {
            diagrams_panel(t, m, list, buf, false);
        }
        main_view(t, m, rest, buf, true);
    }
    if map.width > 0 {
        // World map: the main checkout, then each worktree as a level.
        let block = panel(t, "World map", "planet", false);
        let inner = block.inner(map);
        block.render(map, buf);
        let mut lines = vec![];
        for (i, w) in m.worktrees.iter().enumerate() {
            let (mark, c) = match w.radar {
                Some((true, _)) => ("✖", "err"),
                Some((false, _)) => ("!", "warn"),
                None if w.is_main => ("★", "accent2"),
                None => ("●", "ok"),
            };
            if i > 0 {
                lines.push(Line::styled("  ┃", fg(t, "faint")));
            }
            rows_hit(m, inner, lines.len() as u16, 1, Act::Worktree(i));
            let mut l = vec![Span::styled(format!(" {mark} "), fg(t, c).add_modifier(Modifier::BOLD)), Span::styled(t.title(&w.branch), fg(t, "fg"))];
            if w.ahead > 0 {
                l.push(Span::styled(format!(" +{}", w.ahead), fg(t, "ok")));
            }
            if let Some((conflict, _)) = w.radar {
                l.push(Span::styled(if conflict { " BOSS FIGHT" } else { " TRAP" }, fg(t, c)));
            }
            lines.push(Line::from(l));
        }
        let h = lines.len() as u16;
        Paragraph::new(lines).render(inner, buf);
        if inner.height > h + 12 {
            widgets::art(t, "mascot", Rect { y: inner.y + h + 1, height: inner.height - h - 1, ..inner }, buf, m.secs);
        }
    }
    // Insert coin.
    fill(buf, foot, t, "bg");
    let blink = ((m.secs * 1.5) as u64).is_multiple_of(2);
    let mut v = vec![Span::styled(if blink { " ▶ PRESS START " } else { "   PRESS START " }, fg(t, "accent").add_modifier(Modifier::BOLD)), Span::raw("  ")];
    for (k, what) in &m.hints {
        v.push(Span::styled(format!("{} ", k.to_uppercase()), fg(t, "accent2").add_modifier(Modifier::BOLD)));
        v.push(Span::styled(format!("{}   ", what.to_uppercase()), fg(t, "dim")));
    }
    let mut acts = vec![None, None];
    acts.extend(widgets::hint_acts(&m.hints));
    let line = Line::from(v);
    m.hits.spans(foot, &line, &acts);
    line.render(foot, buf);
}

// ---- zen ----------------------------------------------------------------------------

fn zen(t: &Theme, m: &Model, area: Rect, buf: &mut Buffer) {
    let [top, rule1, body, rule2, status] = Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0), Constraint::Length(1), Constraint::Length(1)]).areas(area);
    // A tab per session, like a terminal multiplexer.
    let mut v = vec![Span::styled(format!("{} :: ", t.title("cosmo")), fg(t, "accent").add_modifier(Modifier::BOLD)), Span::styled(format!("{} [{}]  ", m.workspace, m.branch), fg(t, "dim"))];
    let mut acts = vec![None, None];
    match m.tab {
        Tab::Sessions => {
            for (i, s) in m.sessions.iter().enumerate() {
                let flag = match s.state {
                    State::Waiting => "!",
                    State::Working => "*",
                    State::Failed => "x",
                    State::Done => "+",
                    _ => "",
                };
                let label = format!(" {}:{}{flag} ", i + 1, s.branch.clone().unwrap_or_default());
                v.push(if i == m.selected { Span::styled(label, on(t, "bg", "accent")) } else { Span::styled(label, fg(t, if s.state == State::Waiting { "warn" } else { "dim" })) });
                acts.push(Some(Act::Session(i)));
            }
        }
        _ if layout_tabs(t) => {
            let (spans, a) = tab_spans(t, m, true);
            v.extend(spans);
            acts.extend(a);
        }
        _ => {}
    }
    let line = Line::from(v);
    let used = line.width() as u16;
    m.hits.spans(top, &line, &acts);
    line.render(top, buf);
    let clock = format!("{} ", m.clock);
    text_at(buf, top, top.right().saturating_sub(clock.width() as u16), &clock, fg(t, "dim"));
    if m.tab == Tab::Sessions && layout_tabs(t) {
        // The other tabs, small, between the sessions and the clock.
        let (spans, a) = zen_tabs(t, m);
        let line = Line::from(spans);
        let w = line.width() as u16;
        let x = top.right().saturating_sub(clock.width() as u16 + w + 1);
        if top.height > 0 && x > top.x + used {
            let r = Rect { x, width: w, ..top };
            m.hits.spans(r, &line, &a);
            line.render(r, buf);
        }
    }
    let rule = if t.icons == Icons::Ascii { "-" } else { "─" };
    text_at(buf, rule1, rule1.x, rule.repeat(rule1.width as usize), fg(t, "faint"));
    text_at(buf, rule2, rule2.x, rule.repeat(rule2.width as usize), fg(t, "faint"));
    match m.tab {
        Tab::Sessions => {
            m.hits.add(body, Act::Pane);
            Paragraph::new(widgets::ansi_lines(t, &m.term)).wrap(Wrap { trim: false }).render(body.inner(Margin { horizontal: 1, vertical: 0 }), buf)
        }
        Tab::Code => widgets::editor(t, m, body, buf, true, false),
        Tab::Diagrams => {
            if let Some(doc) = &m.doc {
                canvas::draw(t, doc, body, buf, m.secs);
                m.canvas.set(body);
                m.hits.add(body, Act::Canvas);
            }
        }
        Tab::Screens => screens_view(t, m, body, buf, true),
    }
    // Status: mode, hints, then numbers on the right.
    let mut v = vec![Span::styled(format!("-- {} -- ", m.mode), fg(t, "accent").add_modifier(Modifier::BOLD))];
    for (k, what) in &m.hints {
        v.push(Span::styled(k.replace("ctrl+", "^"), fg(t, "fg")));
        v.push(Span::styled(format!(" {what}  "), fg(t, "dim")));
    }
    let mut acts = vec![None];
    acts.extend(widgets::hint_acts(&m.hints));
    let line = Line::from(v);
    m.hits.spans(status, &line, &acts);
    line.render(status, buf);
    let ctx = m.selected_session().and_then(|s| s.context).unwrap_or(0.);
    let (a, b) = t.meter(ctx, 10);
    let right = format!("[{a}{b}] ctx {:.0}%  wt:{} radar:{} ", ctx * 100., m.worktrees.len(), m.radar.len());
    if status.width as usize > right.width() + 70 {
        text_at(buf, status, status.right() - right.width() as u16, &right, fg(t, "dim"));
    }
    // The notice that matters most, over the top rule.
    if let Some((lvl, text)) = m.notices.iter().find(|(l, _)| matches!(l, Level::Warn | Level::Err)) {
        let s = format!(" {} {} ", if *lvl == Level::Err { "!!" } else { "!" }, text);
        let w = s.width() as u16;
        if rule1.width > w + 4 {
            text_at(buf, rule1, rule1.right() - w - 2, &s, fg(t, if *lvl == Level::Err { "err" } else { "warn" }));
        }
    }
    let _ = Alignment::Left;
}

/// Zen's tabs when the top line lists sessions: `[2:code]`-style, short.
fn zen_tabs(t: &Theme, m: &Model) -> (Vec<Span<'static>>, Vec<Option<Act>>) {
    let (mut v, mut acts) = (vec![], vec![]);
    for (i, (tab, name, _)) in tabs_of(t).into_iter().enumerate() {
        let id = TABS.iter().find(|x| x.0 == tab).map(|x| x.1).unwrap_or("");
        // Short: the usual ones have fixed short names; a theme's own names are cut.
        let short = match (t.tabs.labels.contains_key(id), id) {
            (false, "sessions") => "sess".to_string(),
            (false, "diagrams") => "diag".to_string(),
            (false, "screens") => "scrn".to_string(),
            _ => name.to_lowercase().chars().take(4).collect(),
        };
        let label = format!("{}:{}", i + 1, t.title(&short));
        v.push(Span::styled(label, if m.tab == tab { fg(t, "accent").add_modifier(Modifier::BOLD) } else { fg(t, "faint") }));
        v.push(Span::raw(" "));
        acts.extend([Some(Act::Tab(tab)), None]);
    }
    (v, acts)
}

/// Text on `row`'s line from column `x`, when the row is on screen.
fn text_at(buf: &mut Buffer, row: Rect, x: u16, s: impl AsRef<str>, style: Style) {
    if row.height == 0 || x >= row.right() {
        return;
    }
    buf.set_stringn(x, row.y, s, (row.right() - x) as usize, style);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every layout, in every built-in theme and tab, at sizes from a
    /// sliver to a wall: nothing panics, and a normal size draws something.
    #[test]
    fn every_layout_draws_at_any_size() {
        for (id, _) in crate::theme::BUILTIN {
            let t = Theme::builtin(id).unwrap();
            for layout in crate::theme::LAYOUTS {
                for tab in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens] {
                    let mut m = Model::demo(tab, 1.3);
                    for (w, h) in [(1, 1), (8, 3), (20, 5), (40, 10), (60, 16), (80, 24), (100, 30), (140, 42), (220, 60)] {
                        let area = Rect::new(0, 0, w, h);
                        let mut buf = Buffer::empty(area);
                        draw(&t, layout, &m, area, &mut buf);
                        if (w, h) == (80, 24) {
                            let text: String = buf.content().iter().map(|c| c.symbol()).collect();
                            assert!(text.trim().len() > 100, "{id}/{layout}/{tab:?} drew almost nothing");
                        }
                        if let Some(d) = m.doc.as_mut() {
                            d.fit(w, h);
                        }
                    }
                }
            }
        }
    }

    /// Every layout gives the mouse the four tabs, every session and the
    /// key hints, at a normal size, in every tab.
    #[test]
    fn every_layout_is_clickable() {
        let t = Theme::builtin("orbit").unwrap();
        for layout in crate::theme::LAYOUTS {
            for tab in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens] {
                let m = Model::demo(tab, 0.);
                let area = Rect::new(0, 0, 140, 42);
                let mut buf = Buffer::empty(area);
                draw(&t, layout, &m, area, &mut buf);
                let all: Vec<Act> = m.hits.all().into_iter().map(|(_, a)| a).collect();
                for want in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens] {
                    assert!(all.contains(&Act::Tab(want)), "{layout}/{tab:?}: no {want:?} tab to click");
                }
                assert!(all.iter().any(|a| matches!(a, Act::Key(_))), "{layout}/{tab:?}: no key hints to click");
                if tab == Tab::Sessions {
                    for i in 0..m.sessions.len() {
                        assert!(all.contains(&Act::Session(i)), "{layout}: session {i} cannot be clicked");
                    }
                }
                if tab == Tab::Diagrams {
                    assert!(all.contains(&Act::Canvas), "{layout}: no canvas");
                }
            }
        }
        // A click lands on what is drawn there: the second session's rows.
        let m = Model::demo(Tab::Sessions, 0.);
        let area = Rect::new(0, 0, 140, 42);
        let mut buf = Buffer::empty(area);
        draw(&t, "orbit", &m, area, &mut buf);
        let (r, _) = m.hits.all().into_iter().find(|(_, a)| *a == Act::Session(1)).unwrap();
        let text: String = (r.x..r.right()).map(|x| buf[(x, r.y)].symbol().to_string()).collect();
        assert!(text.contains("Dark mode"), "{text}");
        // Hover lights the row up.
        m.hits.pointer.set(Some((r.x + 3, r.y)));
        let before = buf[(r.x + 3, r.y)].bg;
        let mut buf2 = Buffer::empty(area);
        draw(&t, "orbit", &m, area, &mut buf2);
        assert_ne!(buf2[(r.x + 3, r.y)].bg, before);
    }

    /// The theme moves the tabs: in every layout and place, each tab is
    /// on screen once, in the theme's order, with its own name; nothing
    /// breaks at any size; hidden means none.
    #[test]
    fn tabs_go_where_the_theme_says() {
        use crate::theme::{TabAlign, TabLook, TabPos};
        let base = Theme::builtin("orbit").unwrap();
        for layout in crate::theme::LAYOUTS {
            for pos in [TabPos::Top, TabPos::Bottom, TabPos::Left, TabPos::Right, TabPos::Hidden] {
                for look in [TabLook::Block, TabLook::Underline, TabLook::Brackets] {
                    let mut t = base.clone();
                    t.tabs.position = pos;
                    t.tabs.look = look;
                    t.tabs.align = Some(TabAlign::End);
                    t.tabs.order = ["screens", "code", "sessions", "diagrams"].map(String::from).to_vec();
                    t.tabs.labels.insert("sessions".into(), "Crew".into());
                    for tab in [Tab::Sessions, Tab::Diagrams] {
                        let m = Model::demo(tab, 0.);
                        for (w, h) in [(1, 1), (20, 5), (40, 10), (80, 24)] {
                            let area = Rect::new(0, 0, w, h);
                            draw(&t, layout, &m, area, &mut Buffer::empty(area));
                        }
                        let area = Rect::new(0, 0, 140, 42);
                        let mut buf = Buffer::empty(area);
                        draw(&t, layout, &m, area, &mut buf);
                        let tabs: Vec<(Rect, Act)> = m.hits.all().into_iter().filter(|(_, a)| matches!(a, Act::Tab(_))).collect();
                        if pos == TabPos::Hidden {
                            assert!(tabs.is_empty(), "{layout}: hidden tabs are drawn");
                            continue;
                        }
                        let order: Vec<Act> = tabs.iter().map(|(_, a)| a.clone()).collect();
                        assert_eq!(order, [Tab::Screens, Tab::Code, Tab::Sessions, Tab::Diagrams].map(Act::Tab).to_vec(), "{layout}/{pos:?}/{look:?}: each once, in order");
                        let (r, _) = &tabs[2];
                        let text: String = (r.x..r.right()).flat_map(|x| (r.y..r.bottom()).map(move |y| (x, y))).map(|p| buf[p].symbol().to_string()).collect();
                        assert!(text.contains("Crew"), "{layout}/{pos:?}: the label is used: {text}");
                        let along = |r: &Rect| if matches!(pos, TabPos::Left | TabPos::Right) { r.y } else { r.x };
                        assert!(tabs.windows(2).all(|p| along(&p[0].0) < along(&p[1].0)), "{layout}/{pos:?}: in order along the bar");
                        let edge = match pos {
                            TabPos::Top => tabs.iter().all(|(r, _)| r.y == 0),
                            TabPos::Bottom => tabs.iter().all(|(r, _)| r.y == 41),
                            TabPos::Left => tabs.iter().all(|(r, _)| r.x == 0),
                            TabPos::Right => tabs.iter().all(|(r, _)| r.right() == 140),
                            _ => true,
                        };
                        assert!(edge, "{layout}/{pos:?}: on its edge: {tabs:?}");
                    }
                }
            }
        }
    }
}
