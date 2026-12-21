//! Drawing a layout: the theme's tab bar if it moved the tabs, the
//! layout's tree of pieces ([`super::tree`], [`super::pieces`]), then what
//! floats over everything (command line, menus, questions, messages).
//!
//! The four built-in layouts are files in `layouts/`:
//!
//! - `orbit`: the base: a sidebar with Orbit, sessions and worktrees, the
//!   agent's terminal beside it.
//! - `cockpit`: a mission-control desk: banner and gauges on top, crew,
//!   channel and telemetry columns, a teletype at the bottom.
//! - `arcade`: a cabinet: player cards across the top, the stage below, a
//!   world map of worktrees, "press start".
//! - `zen`: one pane: the terminal, a tab line and a status line.

use super::model::Model;
use super::mouse;
use super::pieces::{self, align_of, pad_of};
use super::tree::{Ctx, Layout, Node, Size};
use super::widgets::{self, fg, fill, on};
use crate::theme::{Border, Over, TabAlign, TabPos, Theme};
use ratatui::buffer::Buffer;
use ratatui::layout::{Direction, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Widget};

pub use super::model::Tab;

/// Draws `l` and what floats over it.
pub fn draw(t: &Theme, l: &Layout, m: &Model, area: Rect, buf: &mut Buffer) {
    m.hits.clear();
    m.panels.set(0);
    fill(buf, area, t, "bg");
    // A theme can take the tabs out of the layout and put them on a bar of
    // their own; the layout then gets the rest.
    let (rest, bar) = tab_bar_area(t, area);
    let screen = (area.width, area.height);
    node(t, m, &l.root, rest, buf, screen);
    if let Some(bar) = bar {
        let look = pieces::BarLook { left: t.tabs.position == TabPos::Left, align: t.tabs.align, wish: (false, true), fill_bg: true };
        pieces::tab_bar(t, m, bar, look, buf);
    }
    if let Some(s) = &m.settings {
        super::sheet::overlay(t, s, &m.keymap, area, buf, &m.hits, m.anim());
    }
    if let Some(text) = &m.cmdline {
        let dots;
        let text = if m.secret {
            dots = "•".repeat(text.chars().count());
            dots.as_str()
        } else {
            text
        };
        let word = text.split_whitespace().next().unwrap_or("");
        let sel = if m.complete_for == word { m.complete_sel } else { 0 };
        widgets::command_line(t, text, m.prompt.as_deref(), sel, area, buf, &m.hits, &m.cursor);
    }
    if let Some(mn) = &m.menu {
        widgets::menu(t, mn, area, buf, &m.hits);
    }
    if let Some(q) = &m.modal {
        widgets::modal(t, q, area, buf, m.anim(), &m.hits);
    }
    if let Some((level, text, until)) = &m.toast
        && m.secs < *until
    {
        widgets::toast(t, (*level, text), area, buf);
    }
    mouse::paint_hover(t, &m.hits, buf);
}

/// Draws layout `name` (tests and screenshots; the app keeps the loaded one).
pub fn draw_named(t: &Theme, name: &str, m: &Model, area: Rect, buf: &mut Buffer) {
    match Layout::load(name, t) {
        Ok(l) => draw(t, &l, m, area, buf),
        Err(e) => {
            fill(buf, area, t, "bg");
            Line::from(Span::styled(format!("{e:#}"), fg(t, "err"))).render(area, buf);
        }
    }
}

/// The tabs in the order the theme shows them: `1`–`4` and Tab follow it.
pub fn tab_order(t: &Theme) -> Vec<Tab> {
    pieces::tabs_of(t).into_iter().map(|(tab, _, _)| tab).collect()
}

/// Where the theme's own tab bar goes, and what is left for the layout.
fn tab_bar_area(t: &Theme, area: Rect) -> (Rect, Option<Rect>) {
    match t.tabs.position {
        TabPos::Top if area.height >= 6 => (Rect { y: area.y + 1, height: area.height - 1, ..area }, Some(Rect { height: 1, ..area })),
        TabPos::Bottom if area.height >= 6 => (Rect { height: area.height - 1, ..area }, Some(Rect { y: area.bottom() - 1, height: 1, ..area })),
        TabPos::Left | TabPos::Right => {
            let w = pieces::side_bar_width(t);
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

/// What a piece changes while it is drawn: `colors.*`, `border`, `titles`.
fn over_of(t: &Theme, n: &Node) -> Option<Over> {
    let mut o = Over::default();
    for (k, v) in &n.opts {
        if let Some(name) = k.strip_prefix("colors.") {
            if let Some(c) = t.paint(v) {
                o.colors.push((name.to_string(), c));
            }
        } else if k == "border" {
            o.border = Border::parse(v).or(o.border);
        } else if k == "titles" {
            o.upper = Some(v.eq_ignore_ascii_case("upper"));
        }
    }
    (o != Over::default()).then_some(o)
}

/// `area` without `pad`.
fn padded(area: Rect, pad: Option<&str>) -> Rect {
    let Some([top, right, bottom, left]) = pad.and_then(pad_of) else { return area };
    let x = area.x.saturating_add(left).min(area.right());
    let y = area.y.saturating_add(top).min(area.bottom());
    Rect { x, y, width: area.right().saturating_sub(right).saturating_sub(x), height: area.bottom().saturating_sub(bottom).saturating_sub(y) }
}

/// The piece's frame, drawn; what is inside it.
fn frame(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer) -> Rect {
    let def = pieces::find(&n.kind).and_then(|p| p.panel);
    let kind = n.opt("frame").unwrap_or(if def.is_some() { "panel" } else { "off" });
    let (title, icon, focus) = def.unwrap_or(("", "", false));
    let title = n.opt("title").unwrap_or(title);
    let title = pieces::fill_in(t, m, title).unwrap_or_default();
    let icon = n.opt("icon").unwrap_or(icon);
    let focus = n.flag("focus").or_else(|| pieces::focus_of(&n.kind, m)).unwrap_or(focus);
    match kind {
        "panel" => {
            let block = widgets::panel(t, &title, icon, focus);
            let inner = block.inner(area);
            block.render(area, buf);
            inner
        }
        "box" => {
            let mut block = Block::default().borders(Borders::ALL).border_set(t.border().set()).border_style(fg(t, if focus { "border_focus" } else { "border" })).style(on(t, "fg", "surface"));
            if !title.is_empty() {
                block = block.title(widgets::panel_title(t, &title, icon, focus));
            }
            let inner = block.inner(area);
            block.render(area, buf);
            inner
        }
        _ => area,
    }
}

/// Draws node `n` in `area`.
fn node(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer, screen: (u16, u16)) {
    if !pieces::shows(&n.kind, m) {
        return;
    }
    if n.kind == "main" {
        // The open tab's piece, with main's options.
        let i = match m.tab {
            Tab::Sessions => 0,
            Tab::Code => 1,
            Tab::Diagrams => 2,
            Tab::Screens => 3,
            Tab::Project => 4,
        };
        if let Some(c) = n.children.get(i) {
            node(t, m, c, area, buf, screen);
        }
        return;
    }
    let over = over_of(t, n);
    if let Some(o) = &over {
        t.push_over(o.clone());
    }
    if let Some(bg) = n.opt("bg")
        && let Some(c) = t.paint(bg)
    {
        buf.set_style(area, ratatui::style::Style::default().bg(c.color()).fg(t.c("fg").color()));
    }
    let inner = padded(frame(t, m, n, area, buf), n.opt("pad"));
    let cx = Ctx { t, m, w: inner.width, h: inner.height, cols: screen.0, rows: screen.1 };
    match n.kind.as_str() {
        "column" | "row" => {
            let across = n.kind == "row";
            let sizes: Vec<Option<Size>> = n.children.iter().map(|c| c.size_in(&cx, Size::Min(0))).collect();
            let cons: Vec<_> = n.children.iter().zip(&sizes).map(|(c, s)| match s {
                None => ratatui::layout::Constraint::Length(0),
                Some(s) => s.constraint(pieces::natural(t, m, c, across)),
            }).collect();
            let dir = if across { Direction::Horizontal } else { Direction::Vertical };
            let areas = ratatui::layout::Layout::new(dir, cons).spacing(n.num("gap").unwrap_or(0)).split(inner);
            for ((c, s), a) in n.children.iter().zip(&sizes).zip(areas.iter()) {
                if s.is_some() {
                    node(t, m, c, *a, buf, screen);
                }
            }
        }
        "layers" => {
            for c in &n.children {
                let Some(s) = c.size_in(&cx, Size::Min(0)) else { continue };
                let h = match s {
                    Size::Len(h) => h.min(inner.height),
                    Size::Pct(p) => (inner.height as u32 * p as u32 / 100) as u16,
                    Size::Auto => pieces::natural(t, m, c, false).unwrap_or(inner.height).min(inner.height),
                    _ => inner.height,
                };
                node(t, m, c, Rect { height: h, ..inner }, buf, screen);
            }
        }
        "switch" => {
            if let Some(c) = n.children.iter().find(|c| c.size_in(&cx, Size::Min(0)).is_some()) {
                node(t, m, c, inner, buf, screen);
            }
        }
        "line" => line(t, m, n, inner, buf, &cx),
        _ => pieces::draw(t, m, n, inner, buf),
    }
    if over.is_some() {
        t.pop_over();
    }
}

/// A line: pieces flow from the left, `align=end` ones from the right,
/// `align=center` ones sit in the middle.
fn line(t: &Theme, m: &Model, n: &Node, area: Rect, buf: &mut Buffer, cx: &Ctx) {
    if area.height == 0 {
        return;
    }
    let row = Rect { height: 1, ..area };
    struct Item<'a> {
        n: &'a Node,
        spans: Vec<Span<'static>>,
        acts: Vec<Option<mouse::Act>>,
        w: u16,
        pad: [u16; 4],
        align: TabAlign,
        x: u16,
    }
    let mut items: Vec<Item> = n
        .children
        .iter()
        .filter(|c| c.size_in(cx, Size::Auto).is_some())
        .map(|c| {
            let (spans, acts) = pieces::spans(t, m, c);
            let w = match c.size_in(cx, Size::Auto) {
                Some(Size::Len(w)) => w,
                _ => Line::from(spans.clone()).width() as u16,
            };
            let pad = c.opt("pad").and_then(pad_of).unwrap_or([0; 4]);
            Item { n: c, spans, acts, w, pad, align: align_of(c).unwrap_or(TabAlign::Start), x: 0 }
        })
        .collect();
    // From the left.
    let mut x = row.x;
    for it in items.iter_mut().filter(|i| i.align == TabAlign::Start) {
        x = x.saturating_add(it.pad[3]);
        it.x = x;
        x = x.saturating_add(it.w + it.pad[1]);
    }
    let start_end = x;
    // From the right: the last one is rightmost.
    let mut x = row.right();
    for it in items.iter_mut().rev().filter(|i| i.align == TabAlign::End) {
        x = x.saturating_sub(it.pad[1]);
        it.x = x.saturating_sub(it.w).max(row.x);
        x = it.x.saturating_sub(it.pad[3]);
    }
    for it in items.iter_mut().filter(|i| i.align == TabAlign::Center) {
        it.x = row.x + row.width.saturating_sub(it.w) / 2;
    }
    for it in &items {
        if it.w == 0 {
            continue;
        }
        if let Some(room) = it.n.num("room")
            && row.width <= it.w + room
        {
            continue;
        }
        if it.n.flag("optional") == Some(true) && it.align != TabAlign::Start && it.x <= start_end {
            continue;
        }
        let r = Rect { x: it.x, width: it.w, ..row }.intersection(row);
        if let Some(bg) = it.n.opt("bg")
            && let Some(c) = t.paint(bg)
        {
            buf.set_style(r, ratatui::style::Style::default().bg(c.color()));
        }
        let over = over_of(t, it.n);
        if let Some(o) = &over {
            t.push_over(o.clone());
        }
        let line = Line::from(it.spans.clone());
        m.hits.spans(r, &line, &it.acts);
        line.render(r, buf);
        if over.is_some() {
            t.pop_over();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::mouse::Act;

    /// Every layout, in every built-in theme and tab, at sizes from a
    /// sliver to a wall: nothing panics, and a normal size draws something.
    #[test]
    fn every_layout_draws_at_any_size() {
        for (id, _) in crate::theme::BUILTIN {
            let t = Theme::builtin(id).unwrap();
            for layout in crate::theme::LAYOUTS {
                for tab in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens, Tab::Project] {
                    let mut m = Model::demo(tab, 1.3);
                    for (w, h) in [(1, 1), (8, 3), (20, 5), (40, 10), (60, 16), (80, 24), (100, 30), (140, 42), (220, 60)] {
                        let area = Rect::new(0, 0, w, h);
                        let mut buf = Buffer::empty(area);
                        draw_named(&t, layout, &m, area, &mut buf);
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
            for tab in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens, Tab::Project] {
                let m = Model::demo(tab, 0.);
                let area = Rect::new(0, 0, 140, 42);
                let mut buf = Buffer::empty(area);
                draw_named(&t, layout, &m, area, &mut buf);
                let all: Vec<Act> = m.hits.all().into_iter().map(|(_, a)| a).collect();
                for want in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens, Tab::Project] {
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
        draw_named(&t, "orbit", &m, area, &mut buf);
        let (r, _) = m.hits.all().into_iter().find(|(_, a)| *a == Act::Session(1)).unwrap();
        let text: String = (r.x..r.right()).map(|x| buf[(x, r.y)].symbol().to_string()).collect();
        assert!(text.contains("Dark mode"), "{text}");
        // Hover lights the row up.
        m.hits.pointer.set(Some((r.x + 3, r.y)));
        let before = buf[(r.x + 3, r.y)].bg;
        let mut buf2 = Buffer::empty(area);
        draw_named(&t, "orbit", &m, area, &mut buf2);
        assert_ne!(buf2[(r.x + 3, r.y)].bg, before);
    }

    /// Writes every layout, theme, tab and size, cell by cell with what the
    /// mouse can click, to `$LAYOUT_DUMP`: run before and after changing
    /// how layouts are drawn, and compare. `cargo test dump -- --ignored`.
    #[test]
    #[ignore]
    fn dump() {
        use crate::theme::{TabAlign, TabPos};
        let Some(dir) = std::env::var_os("LAYOUT_DUMP") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (id, _) in crate::theme::BUILTIN {
            let base = Theme::builtin(id).unwrap();
            for (moved, pos) in [("", None), ("-top", Some(TabPos::Top)), ("-left", Some(TabPos::Left)), ("-hidden", Some(TabPos::Hidden))] {
                let mut t = base.clone();
                if let Some(p) = pos {
                    t.tabs.position = p;
                    t.tabs.align = Some(TabAlign::Center);
                }
                for layout in ["orbit", "cockpit", "arcade", "zen"] {
                    for tab in [Tab::Sessions, Tab::Code, Tab::Diagrams, Tab::Screens, Tab::Project] {
                        for secs in [0., 1.3] {
                            let mut out = vec![];
                            for (w, h) in [(30, 8), (50, 14), (70, 20), (80, 24), (100, 30), (119, 33), (120, 36), (140, 42), (160, 50), (220, 60)] {
                                let mut m = Model::demo(tab, secs);
                                if let Some(d) = m.doc.as_mut() {
                                    d.fit(60, 20);
                                }
                                let area = Rect::new(0, 0, w, h);
                                let mut buf = Buffer::empty(area);
                                draw_named(&t, layout, &m, area, &mut buf);
                                let cells: Vec<String> = buf.content().iter().map(|c| format!("{}|{:?}|{:?}|{:?}", c.symbol(), c.fg, c.bg, c.modifier)).collect();
                                let hits: Vec<String> = m.hits.all().into_iter().map(|(r, a)| format!("{r:?} {a:?}")).collect();
                                out.push(serde_json::json!({ "w": w, "h": h, "cells": cells, "hits": hits }));
                            }
                            let name = format!("{id}{moved}-{layout}-{tab:?}-{secs}.json");
                            std::fs::write(dir.join(name), serde_json::to_string(&out).unwrap()).unwrap();
                        }
                    }
                }
            }
        }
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
                            draw_named(&t, layout, &m, area, &mut Buffer::empty(area));
                        }
                        let area = Rect::new(0, 0, 140, 42);
                        let mut buf = Buffer::empty(area);
                        draw_named(&t, layout, &m, area, &mut buf);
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
