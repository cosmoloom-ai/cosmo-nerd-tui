//! A diagram drawn in cells the way the desktop app draws it: cosmo-core's
//! drawing of the diagram (its scene: shapes, text, icons, edge routes,
//! label places) put on the cell grid. Straight lines become box-drawing
//! lines (they join: `├`, `┬` …), slants and curves braille dots, text goes
//! in rows (a box shows the rows it has room for), logos and icons are
//! Nerd Font glyphs in their colour. Edges follow the desktop's routes.
//! The picked node or edge takes the focus colour.

use super::logos;
use super::widgets::{cut, fg, fill};
use crate::core::diagram::{CellRect, Doc, EdgeCells, NodeArt, Pick, View};
use crate::theme::color::Rgb;
use crate::theme::{Icons, Theme};
use cosmo_core::diagrams::scene::{Align, Head, Icon, Ink, Paint, Prim, Seg, Stroke, Weight};
use cosmo_core::diagrams::{self, Kind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Draw `doc` in `area` (the view's top-left cell is the area's).
pub fn draw(t: &Theme, doc: &Doc, area: Rect, buf: &mut Buffer, secs: f64) {
    fill(buf, area, t, "bg");
    grid(t, doc, area, buf);
    let mut p = Painter::new(buf, area, t);
    if doc.kind() == Kind::UmlSequence {
        // Its participants, lifelines and messages are one drawing.
        let s = doc.scene();
        let map = Map::view(doc.view);
        for item in &s.items {
            prim(&mut p, t, item, &map, None);
        }
        for item in &s.items {
            text_at(&mut p, t, item, &map);
        }
        return;
    }
    let order = doc.draw_order();
    // Frames under everything (edges go into them).
    for n in order.iter().filter(|n| diagrams::is_container(n)) {
        node(&mut p, t, doc, n, secs);
    }
    let edges = doc.edge_cells();
    for e in &edges {
        edge(&mut p, t, e, doc.pick == Pick::Edge(e.id.clone()));
    }
    for e in &edges {
        label(&mut p, t, e, doc.pick == Pick::Edge(e.id.clone()));
    }
    for n in order.iter().filter(|n| !diagrams::is_container(n)) {
        node(&mut p, t, doc, n, secs);
    }
    // Arrowheads last, so no box hides where an edge ends.
    let cells = |id: &str| doc.d.node(id).map(|n| doc.node_cells(n));
    for (e, edge) in edges.iter().zip(edges.iter().map(|e| doc.d.edge(&e.id))) {
        let boxes = edge.map_or((None, None), |x| (cells(&x.source), cells(&x.target)));
        ends(&mut p, t, e, doc.pick == Pick::Edge(e.id.clone()), boxes);
    }
}

fn grid(t: &Theme, doc: &Doc, area: Rect, buf: &mut Buffer) {
    // A dot every 100 px of the drawing.
    let style = fg(t, "faint");
    let step = 100.;
    let (x0, y0) = doc.view.to_px(0, 0);
    let mut gx = (x0 / step).floor() * step;
    while gx < x0 + area.width as f32 * doc.view.scale {
        let mut gy = (y0 / step).floor() * step;
        while gy < y0 + area.height as f32 * doc.view.row_px() {
            let (c, r) = doc.view.to_cell(gx, gy);
            if c >= 0 && r >= 0 && c < area.width as i32 && r < area.height as i32 {
                buf[(area.x + c as u16, area.y + r as u16)].set_symbol(if t.icons == Icons::Ascii { "." } else { "·" }).set_style(style);
            }
            gy += step;
        }
        gx += step;
    }
}

// ---- the cell painter -------------------------------------------------------

/// The arms of a box-drawing cell.
const U: u8 = 1;
const D: u8 = 2;
const L: u8 = 4;
const R: u8 = 8;

#[derive(Clone, Copy, Default, PartialEq)]
struct Line {
    heavy: bool,
    dashed: bool,
    round: bool,
}

/// Cells being drawn: what lines meet in each (so they join), the braille
/// dots set in it, and whether text is there (dots never go over text).
struct Painter<'a> {
    buf: &'a mut Buffer,
    area: Rect,
    arms: Vec<u8>,
    lines: Vec<Line>,
    dots: Vec<u8>,
    text: Vec<bool>,
    ascii: bool,
}

impl<'a> Painter<'a> {
    fn new(buf: &'a mut Buffer, area: Rect, t: &Theme) -> Painter<'a> {
        let n = area.width as usize * area.height as usize;
        Painter { buf, area, arms: vec![0; n], lines: vec![Line::default(); n], dots: vec![0; n], text: vec![false; n], ascii: t.icons == Icons::Ascii }
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.area.width as i32 && y < self.area.height as i32).then(|| y as usize * self.area.width as usize + x as usize)
    }

    fn cell(&mut self, x: i32, y: i32) -> &mut ratatui::buffer::Cell {
        &mut self.buf[(self.area.x + x as u16, self.area.y + y as u16)]
    }

    /// A line through the cell (`arms` joined to those already there).
    fn arm(&mut self, x: i32, y: i32, arms: u8, line: Line, color: Color) {
        let Some(i) = self.at(x, y) else { return };
        let had = self.arms[i];
        self.arms[i] |= arms;
        self.lines[i] = Line { heavy: line.heavy || (self.lines[i].heavy && had != 0), ..line };
        self.dots[i] = 0;
        self.text[i] = false;
        let g = arm_glyph(self.arms[i], self.lines[i], self.ascii);
        self.cell(x, y).set_symbol(g).set_fg(color);
    }

    fn has_across(&self, x: i32, y: i32) -> bool {
        self.at(x, y).is_some_and(|i| self.arms[i] & (L | R) != 0)
    }

    /// No text and no line across in cells `x0..x1` of row `y`.
    fn free(&self, x0: i32, x1: i32, y: i32) -> bool {
        (x0..x1).all(|x| self.at(x, y).is_none_or(|i| !self.text[i] && self.arms[i] & (L | R) == 0))
    }

    /// One braille dot: `(dx, dy)` in dots, two across and four down a cell.
    fn dot(&mut self, dx: i32, dy: i32, color: Color) {
        let (x, y) = (dx.div_euclid(2), dy.div_euclid(4));
        let Some(i) = self.at(x, y) else { return };
        if self.arms[i] != 0 || self.text[i] {
            return;
        }
        let (cx, cy) = (dx.rem_euclid(2), dy.rem_euclid(4));
        let bit = match (cx, cy) {
            (0, 3) => 6,
            (1, 3) => 7,
            (0, r) => r,
            (_, r) => 3 + r,
        };
        self.dots[i] |= 1 << bit;
        let ch = if self.ascii { '.' } else { char::from_u32(0x2800 + self.dots[i] as u32).unwrap_or('.') };
        self.cell(x, y).set_char(ch).set_fg(color);
    }

    /// Dots from one dot to another.
    fn dot_line(&mut self, a: (i32, i32), b: (i32, i32), color: Color) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for k in 0..=n {
            let f = k as f32 / n as f32;
            self.dot((a.0 as f32 + (b.0 - a.0) as f32 * f).round() as i32, (a.1 as f32 + (b.1 - a.1) as f32 * f).round() as i32, color);
        }
    }

    /// Text from cell `x`; wide characters take two cells.
    fn put(&mut self, x: i32, y: i32, s: &str, style: Style) {
        let mut cx = x;
        for ch in s.chars() {
            let sym = ch.to_string();
            let w = sym.width().max(1) as i32;
            if let Some(i) = self.at(cx, y) {
                self.arms[i] = 0;
                self.dots[i] = 0;
                self.text[i] = true;
                let c = self.cell(cx, y);
                c.set_symbol(&sym);
                if let Some(f) = style.fg {
                    c.set_fg(f);
                }
                if let Some(b) = style.bg {
                    c.set_bg(b);
                }
                c.modifier = style.add_modifier;
            }
            cx += w;
        }
    }

    /// The cell made empty, on `bg`.
    fn clear(&mut self, x: i32, y: i32, bg: Color) {
        let Some(i) = self.at(x, y) else { return };
        self.arms[i] = 0;
        self.dots[i] = 0;
        self.text[i] = false;
        let c = self.cell(x, y);
        c.set_symbol(" ").set_bg(bg);
        c.modifier = Modifier::empty();
    }
}

fn arm_glyph(arms: u8, l: Line, ascii: bool) -> &'static str {
    let across = arms & (L | R) != 0;
    let down = arms & (U | D) != 0;
    if ascii {
        return match (across, down) {
            (true, false) => "-",
            (false, true) => "|",
            _ => "+",
        };
    }
    if !down {
        return if l.heavy { "━" } else if l.dashed { "╌" } else { "─" };
    }
    if !across {
        return if l.heavy { "┃" } else if l.dashed { "╎" } else { "│" };
    }
    let pick = |light: &'static str, round: &'static str, heavy: &'static str| if l.heavy { heavy } else if l.round { round } else { light };
    match arms {
        a if a == D | R => pick("┌", "╭", "┏"),
        a if a == D | L => pick("┐", "╮", "┓"),
        a if a == U | R => pick("└", "╰", "┗"),
        a if a == U | L => pick("┘", "╯", "┛"),
        a if a == U | D | R => pick("├", "├", "┣"),
        a if a == U | D | L => pick("┤", "┤", "┫"),
        a if a == D | L | R => pick("┬", "┬", "┳"),
        a if a == U | L | R => pick("┴", "┴", "┻"),
        _ => pick("┼", "┼", "╋"),
    }
}

// ---- colours ----------------------------------------------------------------

fn ink_rgb(t: &Theme, ink: Ink) -> Rgb {
    t.c(match ink {
        Ink::Fg => "fg",
        Ink::Fg2 | Ink::Fg3 | Ink::Edge => "dim",
        Ink::Fg4 => "faint",
        Ink::Bg => "bg",
        Ink::Card => "surface",
        Ink::Sunk => "raised",
        Ink::Line | Ink::LineStrong => "border",
        Ink::Accent | Ink::AccentText => "accent",
        Ink::Ok => "ok",
        Ink::Warn | Ink::Orange | Ink::Note => "warn",
        Ink::Danger | Ink::Rose => "err",
        Ink::Blue => "info",
        Ink::Violet => "accent2",
    })
}

fn paint(t: &Theme, p: Paint) -> Color {
    let c = ink_rgb(t, p.ink);
    if p.alpha < 0.98 { t.c("bg").mix(c, p.alpha.max(0.45)).color() } else { c.color() }
}

/// A brand colour that reads on the canvas; else the text colour.
fn brand(t: &Theme, hex: u32) -> Color {
    let c = Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    let (a, b) = (c.luminance(), t.c("bg").luminance());
    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    if contrast < 2.2 { t.c("fg").color() } else { c.color() }
}

/// A logo or icon as a Nerd Font glyph (none without a Nerd Font).
fn icon_glyph(t: &Theme, icon: &Icon, p: Paint) -> Option<(&'static str, Color)> {
    if t.icons != Icons::Nerd {
        return None;
    }
    match icon {
        Icon::Tech(slug, hex) => logos::tech(slug).map(|g| (g, brand(t, *hex))),
        Icon::Lucide(name) => logos::lucide(name).map(|g| (g, paint(t, p))),
        Icon::File(_) => logos::lucide("cloud").map(|g| (g, paint(t, p))),
    }
}

// ---- where the drawing's pixels land -----------------------------------------

/// Drawing pixels to cells: a node's own box onto its cells, or the view.
struct Map {
    /// Cell (fractional) of pixel x: `x0 + x * sx`; rows likewise.
    x0: f32,
    y0: f32,
    sx: f32,
    sy: f32,
    /// The cells it may draw in (a node's box), else all.
    clip: Option<CellRect>,
}

impl Map {
    fn view(v: View) -> Map {
        Map { x0: -v.ox / v.scale, y0: -v.oy / v.row_px(), sx: 1. / v.scale, sy: 1. / v.row_px(), clip: None }
    }

    /// A node's art (its box at the origin, `w × h`) on its cells `r`.
    fn node(r: CellRect, w: f32, h: f32) -> Map {
        Map { x0: r.x as f32, y0: r.y as f32, sx: r.w as f32 / w.max(1.), sy: r.h as f32 / h.max(1.), clip: Some(r) }
    }

    fn fx(&self, x: f32) -> f32 {
        self.x0 + x * self.sx
    }

    fn fy(&self, y: f32) -> f32 {
        self.y0 + y * self.sy
    }

    fn col(&self, x: f32) -> i32 {
        let c = self.fx(x).floor() as i32;
        self.clip.map_or(c, |r| c.clamp(r.x, r.x + r.w - 1))
    }

    fn row(&self, y: f32) -> i32 {
        let c = self.fy(y).floor() as i32;
        self.clip.map_or(c, |r| c.clamp(r.y, r.y + r.h - 1))
    }

    fn dot(&self, (x, y): (f32, f32)) -> (i32, i32) {
        let (dx, dy) = ((self.fx(x) * 2.).floor() as i32, (self.fy(y) * 4.).floor() as i32);
        match self.clip {
            Some(r) => (dx.clamp(r.x * 2, (r.x + r.w) * 2 - 1), dy.clamp(r.y * 4, (r.y + r.h) * 4 - 1)),
            None => (dx, dy),
        }
    }

    /// Pixels in one column.
    fn px_per_col(&self) -> f32 {
        1. / self.sx.max(0.0001)
    }

    fn px_per_row(&self) -> f32 {
        1. / self.sy.max(0.0001)
    }
}

// ---- shapes ------------------------------------------------------------------

/// A shape's colour and line: the picked node's take the focus.
#[derive(Clone, Copy)]
struct Over {
    color: Color,
    heavy: bool,
}

fn stroke_line(s: &Stroke, round: bool, over: Option<Over>) -> Line {
    Line { heavy: over.is_some_and(|o| o.heavy), dashed: s.dash.is_some(), round }
}

fn stroke_color(t: &Theme, s: &Stroke, over: Option<Over>) -> Color {
    over.map_or_else(|| paint(t, s.paint), |o| o.color)
}

/// A polyline: straight runs along the grid as box-drawing lines, the rest
/// as dots.
fn poly(p: &mut Painter, pts: &[(f32, f32)], map: &Map, line: Line, color: Color) {
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let flat = (a.1 - b.1).abs() < 0.6 && (a.0 - b.0).abs() >= map.px_per_col() * 0.6;
        let upright = (a.0 - b.0).abs() < 0.6 && (a.1 - b.1).abs() >= map.px_per_row() * 0.6;
        if flat {
            let row = map.row(a.1);
            let (c0, c1) = (map.col(a.0.min(b.0)), map.col(a.0.max(b.0)));
            for c in c0..=c1 {
                let arms = if c0 == c1 { L | R } else { (if c > c0 { L } else { 0 }) | (if c < c1 { R } else { 0 }) };
                p.arm(c, row, arms, line, color);
            }
        } else if upright {
            let col = map.col(a.0);
            let (r0, r1) = (map.row(a.1.min(b.1)), map.row(a.1.max(b.1)));
            for r in r0..=r1 {
                let arms = if r0 == r1 { U | D } else { (if r > r0 { U } else { 0 }) | (if r < r1 { D } else { 0 }) };
                p.arm(col, r, arms, line, color);
            }
        } else {
            p.dot_line(map.dot(a), map.dot(b), color);
        }
    }
}

/// The points of a path, one list per piece (and whether it closes).
fn flatten(segs: &[Seg]) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut out: Vec<(Vec<(f32, f32)>, bool)> = vec![];
    let mut cur: Vec<(f32, f32)> = vec![];
    let last = |cur: &Vec<(f32, f32)>| cur.last().copied().unwrap_or((0., 0.));
    for s in segs {
        match *s {
            Seg::Move(p) => {
                if cur.len() > 1 {
                    out.push((std::mem::take(&mut cur), false));
                }
                cur = vec![p];
            }
            Seg::Line(p) => cur.push(p),
            Seg::Quad(c, p) => {
                let a = last(&cur);
                for i in 1..=8 {
                    let t = i as f32 / 8.;
                    let u = 1. - t;
                    cur.push((u * u * a.0 + 2. * u * t * c.0 + t * t * p.0, u * u * a.1 + 2. * u * t * c.1 + t * t * p.1));
                }
            }
            Seg::Cubic(c1, c2, p) => {
                let a = last(&cur);
                for i in 1..=12 {
                    let t = i as f32 / 12.;
                    let u = 1. - t;
                    let (k0, k1, k2, k3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                    cur.push((k0 * a.0 + k1 * c1.0 + k2 * c2.0 + k3 * p.0, k0 * a.1 + k1 * c1.1 + k2 * c2.1 + k3 * p.1));
                }
            }
            Seg::Close => {
                if let Some(&first) = cur.first() {
                    cur.push(first);
                }
                out.push((std::mem::take(&mut cur), true));
            }
        }
    }
    if cur.len() > 1 {
        out.push((cur, false));
    }
    out
}

/// A solid fill worth showing: ink, not a card's or the canvas's colour,
/// and not a faint tint (cards are outlines here).
fn solid(f: Option<Paint>) -> Option<Paint> {
    f.filter(|f| f.alpha >= 0.6 && !matches!(f.ink, Ink::Card | Ink::Bg | Ink::Sunk))
}

fn inside(pts: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
    let mut odd = false;
    for w in pts.windows(2) {
        let ((x1, y1), (x2, y2)) = (w[0], w[1]);
        if (y1 > y) != (y2 > y) && x < x1 + (y - y1) / (y2 - y1) * (x2 - x1) {
            odd = !odd;
        }
    }
    odd
}

/// Dots inside a closed outline.
fn fill_dots(p: &mut Painter, pts: &[(f32, f32)], map: &Map, color: Color) {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let (a, b) = (map.dot((x0, y0)), map.dot((x1, y1)));
    for dy in a.1..=b.1 {
        for dx in a.0..=b.0 {
            // The dot's centre in pixels.
            let px = ((dx as f32 + 0.5) / 2. - map.x0) / map.sx;
            let py = ((dy as f32 + 0.5) / 4. - map.y0) / map.sy;
            if inside(pts, (px, py)) {
                p.dot(dx, dy, color);
            }
        }
    }
}

/// One shape (text and icons are placed after: [`flow`]).
fn prim(p: &mut Painter, t: &Theme, item: &Prim, map: &Map, over: Option<Over>) {
    match item {
        Prim::Rect { r, radius, fill, stroke } => {
            let pts = [(r.x, r.y), (r.x + r.w, r.y), (r.x + r.w, r.y + r.h), (r.x, r.y + r.h), (r.x, r.y)];
            if let Some(f) = solid(*fill) {
                let color = paint(t, f);
                if r.h < map.px_per_row() * 1.2 {
                    // A bar (fork, join): a heavy line.
                    let y = r.y + r.h / 2.;
                    poly(p, &[(r.x, y), (r.x + r.w, y)], map, Line { heavy: true, ..Line::default() }, color);
                } else {
                    for row in map.row(r.y)..=map.row(r.y + r.h - 0.01) {
                        for col in map.col(r.x)..=map.col(r.x + r.w - 0.01) {
                            if p.at(col, row).is_some() {
                                p.cell(col, row).set_bg(color);
                            }
                        }
                    }
                }
            }
            if let Some(s) = stroke {
                poly(p, &pts, map, stroke_line(s, *radius >= 5., over), stroke_color(t, s, over));
            }
        }
        Prim::Ellipse { r, fill, stroke } => {
            let (cx, cy, rx, ry) = (r.x + r.w / 2., r.y + r.h / 2., r.w / 2., r.h / 2.);
            let small = r.w < map.px_per_col() * 3. || r.h < map.px_per_row() * 1.5;
            if small {
                // A dot: the initial and final states, a head.
                let glyph = if solid(*fill).is_some() { if p.ascii { "*" } else { "●" } } else if p.ascii { "o" } else { "○" };
                let color = solid(*fill).map(|f| paint(t, f)).or(stroke.as_ref().map(|s| stroke_color(t, s, over))).unwrap_or(Color::Reset);
                let (col, row) = (map.col(cx), map.row(cy));
                p.put(col, row, glyph, Style::default().fg(color));
                return;
            }
            let pts: Vec<(f32, f32)> = (0..=72).map(|i| i as f32 / 72. * std::f32::consts::TAU).map(|a| (cx + rx * a.cos(), cy + ry * a.sin())).collect();
            if let Some(f) = solid(*fill) {
                fill_dots(p, &pts, map, paint(t, f));
            }
            if let Some(s) = stroke {
                let color = stroke_color(t, s, over);
                for w in pts.windows(2) {
                    p.dot_line(map.dot(w[0]), map.dot(w[1]), color);
                }
            }
        }
        Prim::Path { segs, fill, stroke } => {
            for (pts, closed) in flatten(segs) {
                // A small closed shape is an arrowhead: a glyph pointing
                // the way its tip does.
                if closed && let Some(g) = small_head(&pts, map, p.ascii) {
                    let color = solid(*fill).map(|f| paint(t, f)).or(stroke.as_ref().map(|s| stroke_color(t, s, over))).unwrap_or(Color::Reset);
                    let (x, y) = tip(&pts);
                    p.put(map.col(x), map.row(y), g, Style::default().fg(color));
                    continue;
                }
                if closed && let Some(f) = solid(*fill) {
                    fill_dots(p, &pts, map, paint(t, f));
                }
                if let Some(s) = stroke {
                    poly(p, &pts, map, stroke_line(s, false, over), stroke_color(t, s, over));
                }
            }
        }
        Prim::Text { .. } | Prim::Icon { .. } => {}
    }
}

/// A closed shape's corners (the point that closes it not twice) and
/// their middle.
fn corners(pts: &[(f32, f32)]) -> (&[(f32, f32)], (f32, f32)) {
    let c = match pts {
        [first, rest @ .., last] if rest.len() >= 2 && (first.0 - last.0).abs() < 0.01 && (first.1 - last.1).abs() < 0.01 => &pts[..pts.len() - 1],
        _ => pts,
    };
    let n = c.len().max(1) as f32;
    (c, (c.iter().map(|p| p.0).sum::<f32>() / n, c.iter().map(|p| p.1).sum::<f32>() / n))
}

/// The corner of a shape farthest from its middle.
fn tip(pts: &[(f32, f32)]) -> (f32, f32) {
    let (c, (cx, cy)) = corners(pts);
    c.iter().copied().max_by(|a, b| ((a.0 - cx).powi(2) + (a.1 - cy).powi(2)).total_cmp(&((b.0 - cx).powi(2) + (b.1 - cy).powi(2)))).unwrap_or((cx, cy))
}

/// A head's glyph for a closed shape under two cells across and a row and
/// a half down, pointing from its middle to its tip.
fn small_head(pts: &[(f32, f32)], map: &Map, ascii: bool) -> Option<&'static str> {
    if pts.len() < 3 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in pts {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x1 - x0 > map.px_per_col() * 2. || y1 - y0 > map.px_per_row() * 1.5 {
        return None;
    }
    let (_, (cx, cy)) = corners(pts);
    let (tx, ty) = tip(pts);
    // Rows are about twice as tall as columns are wide.
    let (dx, dy) = ((tx - cx) / map.px_per_col(), (ty - cy) / map.px_per_row() * 2.);
    let g = if dx.abs() >= dy.abs() {
        if dx >= 0. { if ascii { ">" } else { "▶" } } else if ascii { "<" } else { "◀" }
    } else if dy >= 0. {
        if ascii { "v" } else { "▼" }
    } else if ascii {
        "^"
    } else {
        "▲"
    };
    Some(g)
}

/// Text or an icon where the drawing puts it (a sequence diagram's).
fn text_at(p: &mut Painter, t: &Theme, item: &Prim, map: &Map) {
    match item {
        Prim::Text { x, y, w, text, size, weight, italic, paint: pt, align, .. } => {
            let row = map.row(y + size * 0.6);
            let s = cut(text, ((w * map.sx).floor() as usize).max(1));
            let n = s.width() as i32;
            let col = match align {
                Align::Left => map.col(*x),
                Align::Center => map.col(x + w / 2.) - n / 2,
                Align::Right => map.col(x + w) - n,
            };
            // Over a line (a message's), the row above it.
            let row = if (col..col + n).any(|c| p.has_across(c, row)) { row - 1 } else { row };
            p.put(col, row, &s, text_style(t, *pt, *weight, *italic));
        }
        Prim::Icon { r, icon, paint: pt } => {
            if let Some((g, c)) = icon_glyph(t, icon, *pt) {
                p.put(map.col(r.x + r.w / 2.), map.row(r.y + r.h / 2.), g, Style::default().fg(c));
            }
        }
        _ => {}
    }
}

fn text_style(t: &Theme, pt: Paint, weight: Weight, italic: bool) -> Style {
    let mut s = Style::default().fg(paint(t, pt));
    if weight == Weight::Bold {
        s = s.add_modifier(Modifier::BOLD);
    }
    if italic {
        s = s.add_modifier(Modifier::ITALIC);
    }
    s
}

// ---- nodes -------------------------------------------------------------------

fn node(p: &mut Painter, t: &Theme, doc: &Doc, n: &diagrams::Node, secs: f64) {
    let r = doc.node_cells(n);
    let art = doc.node_art(n);
    let picked = doc.pick == Pick::Node(n.id.clone());
    let linking = doc.linking.as_deref() == Some(n.id.as_str());
    let over = if linking {
        let c = if ((secs * 3.) as u64).is_multiple_of(2) { "accent2" } else { "accent" };
        Some(Over { color: t.c(c).color(), heavy: true })
    } else if picked {
        Some(Over { color: t.c("border_focus").color(), heavy: true })
    } else {
        None
    };
    if !diagrams::is_container(n) {
        // Nothing under a box shows through it.
        let bg = t.c("bg").color();
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                p.clear(x, y, bg);
            }
        }
    }
    let map = Map::node(r, art.w, art.h);
    let seps = separators(&art);
    for (i, item) in art.prims.iter().enumerate() {
        if !seps.contains(&i) {
            prim(p, t, item, &map, over);
        }
    }
    flow(p, t, &art, &map, r, &seps, over);
}

/// The full-width lines inside a box (a class's compartments, a table's
/// header): they go in the rows between the text, as the text does.
fn separators(art: &NodeArt) -> Vec<usize> {
    art.prims
        .iter()
        .enumerate()
        .filter(|(_, it)| match it {
            Prim::Path { segs, fill: None, stroke: Some(_) } => match segs.as_slice() {
                [Seg::Move(a), Seg::Line(b)] => (a.1 - b.1).abs() < 0.5 && (a.0 - b.0).abs() >= art.w * 0.8 && a.1 > 4. && a.1 < art.h - 4.,
                _ => false,
            },
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

/// Text placed on a line: its first cell, the text, its style and a glyph
/// before it.
type Piece<'a> = (i32, String, Style, Option<(&'a str, Color)>);

enum Flow<'a> {
    Text { x: f32, w: f32, text: &'a str, style: Style, align: Align, icon: Option<(&'static str, Color)> },
    /// Its centre's x, the glyph and its colour.
    Icon(f32, &'static str, Color),
    Rule(&'a Stroke),
}

/// Text, icons and compartment lines down the box, a row each, at or
/// below where the drawing has them; text level with other text (a
/// column's key, name and type) shares its row, the left one cut where the
/// next begins. A row that is taken (a border, the row above) pushes a
/// line down; what has no row left is left out, and `…` says so. With
/// fewer rows than lines, an icon goes before the title instead of above.
fn flow(p: &mut Painter, t: &Theme, art: &NodeArt, map: &Map, r: CellRect, seps: &[usize], over: Option<Over>) {
    let mut items: Vec<(f32, Flow)> = vec![];
    for (i, it) in art.prims.iter().enumerate() {
        match it {
            Prim::Text { x, y, w, text, size, weight, italic, paint: pt, align, .. } => {
                items.push((y + size * 0.6, Flow::Text { x: *x, w: *w, text, style: text_style(t, *pt, *weight, *italic), align: *align, icon: None }));
            }
            Prim::Icon { r: ir, icon, paint: pt } => {
                if let Some(g) = icon_glyph(t, icon, *pt) {
                    items.push((ir.y + ir.h / 2., Flow::Icon(ir.x + ir.w / 2., g.0, g.1)));
                }
            }
            Prim::Path { stroke: Some(s), segs, .. } if seps.contains(&i) => {
                let y = match segs.first() {
                    Some(Seg::Move(a)) => a.1,
                    _ => 0.,
                };
                items.push((y, Flow::Rule(s)));
            }
            _ => {}
        }
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Lines: items level with each other (rules stand alone).
    let mut levels: Vec<(f32, Vec<Flow>)> = vec![];
    for (y, it) in items {
        match levels.last_mut() {
            Some((ly, v)) if (y - *ly).abs() < 5. && !matches!(it, Flow::Rule(_)) && !v.iter().any(|f| matches!(f, Flow::Rule(_))) => v.push(it),
            _ => levels.push((y, vec![it])),
        }
    }
    // Too few rows: an icon alone on its line joins the text below it.
    let rows = (r.h - 2).max(1) as usize;
    if levels.len() > rows {
        let mut merged: Vec<(f32, Vec<Flow>)> = vec![];
        let mut pending = None;
        for (y, v) in levels {
            match v.as_slice() {
                [Flow::Icon(_, g, c)] => pending = Some((*g, *c)),
                _ => {
                    let mut v = v;
                    if let Some(icon) = pending.take()
                        && let Some(Flow::Text { icon: slot, .. }) = v.iter_mut().find(|f| matches!(f, Flow::Text { .. }))
                    {
                        *slot = Some(icon);
                    }
                    merged.push((y, v));
                }
            }
        }
        levels = merged;
    }
    let (left, right) = (r.x + 1, r.x + r.w - 2);
    let room = (right - left + 1).max(1);
    let mut next = r.y;
    let mut prev_y: Option<f32> = None;
    let mut last_text: Option<(i32, i32)> = None;
    let mut dropped = false;
    for (y, line) in levels {
        // Where the drawing has it, but no further below the line above
        // than the drawing's gap is worth in rows.
        let gap = prev_y.map_or(i32::MAX, |py| ((y - py) / map.px_per_row() - 1.).max(0.).floor() as i32);
        let mut row = map.row(y).min(next.saturating_add(gap)).max(next);
        prev_y = Some(y);
        if let [Flow::Rule(s)] = line.as_slice() {
            if row >= r.y + r.h - 1 {
                dropped = true;
                continue;
            }
            let (l, color) = (stroke_line(s, false, over), stroke_color(t, s, over));
            for c in r.x..r.x + r.w {
                let arms = (if c > r.x { L } else { 0 }) | (if c < r.x + r.w - 1 { R } else { 0 });
                p.arm(c, row, arms, l, color);
            }
            next = row + 1;
            continue;
        }
        // Each piece: (start, text, style, lead glyph).
        let mut pieces: Vec<Piece> = vec![];
        for f in &line {
            match f {
                Flow::Text { x, w, text, style, align, icon } => {
                    let lead = icon.map_or(0, |(g, _)| g.width() as i32 + 1);
                    let s = cut(text, (room - lead).max(1) as usize);
                    let n = s.width() as i32 + lead;
                    let start = match align {
                        Align::Left => map.col(*x),
                        Align::Center => map.fx(x + w / 2.).floor() as i32 - n / 2,
                        Align::Right => map.col(x + w) - n + 1,
                    }
                    .clamp(left, (right - n + 1).max(left));
                    pieces.push((start, s, *style, *icon));
                }
                Flow::Icon(cx, g, c) => {
                    let start = if line.len() == 1 { r.x + r.w / 2 - g.width() as i32 / 2 } else { map.col(*cx).clamp(left, right) };
                    pieces.push((start, g.to_string(), Style::default().fg(*c), None));
                }
                Flow::Rule(_) => {}
            }
        }
        pieces.sort_by_key(|p| p.0);
        // The left one ends where the next begins.
        for i in 0..pieces.len().saturating_sub(1) {
            let lead = pieces[i].3.map_or(0, |(g, _)| g.width() as i32 + 1);
            let until = pieces[i + 1].0 - 1 - pieces[i].0 - lead;
            if (pieces[i].1.width() as i32) > until {
                pieces[i].1 = cut(&pieces[i].1, until.max(1) as usize);
            }
        }
        let width = |pc: &Piece| pc.1.width() as i32 + pc.3.map_or(0, |(g, _)| g.width() as i32 + 1);
        let blocked = |p: &Painter, row: i32| pieces.iter().any(|pc| (pc.0..pc.0 + width(pc)).any(|c| p.has_across(c, row)));
        while row < r.y + r.h && blocked(p, row) {
            row += 1;
        }
        if row >= r.y + r.h {
            dropped = true;
            continue;
        }
        for pc in &pieces {
            let mut x = pc.0;
            if let Some((g, c)) = pc.3 {
                p.put(x, row, g, Style::default().fg(c));
                x += g.width() as i32 + 1;
            }
            p.put(x, row, &pc.1, pc.2);
            last_text = Some((x + pc.1.width() as i32, row));
        }
        next = row + 1;
    }
    if dropped && let Some((end, row)) = last_text {
        p.put(end.min(right), row, if p.ascii { "~" } else { "…" }, fg(t, "faint"));
    }
}

// ---- edges -------------------------------------------------------------------

fn edge_look(t: &Theme, e: &EdgeCells, picked: bool) -> (Line, Color) {
    let line = Line { heavy: picked, dashed: e.style.stroke.dash.is_some(), round: true };
    let color = if picked { t.c("border_focus").color() } else { paint(t, e.style.stroke.paint) };
    (line, color)
}

fn edge(p: &mut Painter, t: &Theme, e: &EdgeCells, picked: bool) {
    let (line, color) = edge_look(t, e, picked);
    let path = &e.path;
    let dir = |a: (i32, i32), b: (i32, i32)| -> u8 {
        match (b.0 - a.0, b.1 - a.1) {
            (1, _) => R,
            (-1, _) => L,
            (_, 1) => D,
            _ => U,
        }
    };
    for (i, &c) in path.iter().enumerate() {
        let mut arms = 0;
        if i > 0 {
            arms |= dir(c, path[i - 1]);
        }
        if i + 1 < path.len() {
            arms |= dir(c, path[i + 1]);
        }
        // An end: the line goes on through it.
        if path.len() == 1 {
            arms = L | R;
        } else if arms.count_ones() == 1 {
            arms |= match arms {
                L => R,
                R => L,
                U => D,
                _ => U,
            };
        }
        p.arm(c.0, c.1, arms, line, color);
    }
}

fn label(p: &mut Painter, t: &Theme, e: &EdgeCells, picked: bool) {
    let Some(((x, y), text, w)) = &e.label else { return };
    let s = format!(" {} ", cut(text, (*w).max(4) as usize));
    let n = s.width() as i32;
    let style = Style::default().fg(if picked { t.c("accent").color() } else { t.c("dim").color() }).bg(t.c("bg").color());
    p.put(x - n / 2, *y, &s, style);
}

/// The heads (and a relation's cardinalities) where the edge ends.
fn ends(p: &mut Painter, t: &Theme, e: &EdgeCells, picked: bool, boxes: (Option<CellRect>, Option<CellRect>)) {
    let (_, color) = edge_look(t, e, picked);
    let path = &e.path;
    let n = path.len();
    if n == 0 {
        return;
    }
    // The way into the box at each end.
    let into = |at: usize, from: usize| -> (i32, i32) {
        if n < 2 {
            return (1, 0);
        }
        let (a, b) = (path[from], path[at]);
        ((b.0 - a.0).signum(), (b.1 - a.1).signum())
    };
    // Pointing at the box it is next to, else the way the path went.
    let toward = |(x, y): (i32, i32), r: Option<CellRect>| -> Option<(i32, i32)> {
        let r = r?;
        let within_x = x >= r.x && x < r.x + r.w;
        let within_y = y >= r.y && y < r.y + r.h;
        if within_x && y == r.y - 1 {
            Some((0, 1))
        } else if within_x && y == r.y + r.h {
            Some((0, -1))
        } else if within_y && x == r.x - 1 {
            Some((1, 0))
        } else if within_y && x == r.x + r.w {
            Some((-1, 0))
        } else {
            None
        }
    };
    let ends = [(n - 1, n.saturating_sub(2), e.style.end, e.style.tgt_card.as_deref(), boxes.1), (0, 1.min(n - 1), e.style.start, e.style.src_card.as_deref(), boxes.0)];
    for (at, from, head, card, r) in ends {
        let (x, y) = path[at];
        let d = toward((x, y), r).unwrap_or_else(|| into(at, from));
        if let Some(g) = head_glyph(head, d, p.ascii) {
            p.put(x, y, g, Style::default().fg(color));
        }
        let text = match head {
            Head::One => Some("1"),
            Head::ZeroOne => Some("0..1"),
            Head::Many => Some("*"),
            Head::OneMany => Some("1..*"),
            Head::ZeroMany => Some("0..*"),
            _ => None,
        }
        .map(str::to_string)
        .or(card.map(str::to_string));
        if let Some(text) = text {
            // Beside the end, off the line.
            let w = text.width() as i32;
            let spots = if d.1 == 0 { [(if d.0 > 0 { x - w + 1 } else { x }, y - 1), (if d.0 > 0 { x - w + 1 } else { x }, y + 1)] } else { [(x + 1, y - d.1), (x - w, y - d.1)] };
            if let Some(&(tx, ty)) = spots.iter().find(|&&(tx, ty)| p.free(tx, tx + w, ty) && (tx..tx + w).all(|c| p.at(c, ty).is_none_or(|i| p.arms[i] == 0))) {
                p.put(tx, ty, &text, Style::default().fg(t.c("dim").color()));
            }
        }
    }
}

fn head_glyph(h: Head, (dx, dy): (i32, i32), ascii: bool) -> Option<&'static str> {
    let by = |r: &'static str, l: &'static str, d: &'static str, u: &'static str| Some(if dx > 0 { r } else if dx < 0 { l } else if dy > 0 { d } else { u });
    if ascii {
        return match h {
            Head::None | Head::One | Head::ZeroOne | Head::Many | Head::OneMany | Head::ZeroMany => None,
            Head::Diamond | Head::DiamondFilled => Some("o"),
            _ => by(">", "<", "v", "^"),
        };
    }
    match h {
        Head::Filled => by("▶", "◀", "▼", "▲"),
        Head::Open => by("▸", "◂", "▾", "▴"),
        Head::Triangle => by("▷", "◁", "▽", "△"),
        Head::Diamond => Some("◇"),
        Head::DiamondFilled => Some("◆"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::diagram::Doc;
    use cosmo_core::diagrams::Diagram;

    fn render(d: Diagram, cols: u16, rows: u16) -> (Buffer, Theme) {
        let t = Theme::builtin("orbit").unwrap();
        let mut doc = Doc::new(Some("x".into()), d);
        doc.fit(cols, rows);
        let area = Rect::new(0, 0, cols, rows);
        let mut buf = Buffer::empty(area);
        draw(&t, &doc, area, &mut buf, 0.);
        (buf, t)
    }

    fn text(buf: &Buffer) -> String {
        let a = buf.area;
        (a.top()..a.bottom()).map(|y| (a.left()..a.right()).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    /// Every diagram in `$DIAGRAM_DUMP` drawn, as snapshot rows, to
    /// `$DIAGRAM_DUMP/out/<name>.json` (a page shows them to compare with
    /// the desktop app).
    #[test]
    #[ignore]
    fn dump() {
        let Some(dir) = std::env::var_os("DIAGRAM_DUMP") else { return };
        let dir = std::path::PathBuf::from(dir);
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let (cols, rows) = (160, 60);
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = f.path();
            if p.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let d: Diagram = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let (buf, t) = render(d, cols, rows);
            let v = crate::ui::snapshot::capture(&buf, &t);
            std::fs::write(out.join(p.file_name().unwrap()), v.to_string()).unwrap();
        }
    }

    #[test]
    fn shapes_and_logos_as_the_desktop_draws_them() {
        let d: Diagram = serde_json::from_value(serde_json::json!({
            "title": "t", "kind": "c4-container",
            "nodes": [
                {"id": "db", "type": "database", "label": "Orders", "position": {"x": 0, "y": 0}, "data": {"tech": "PostgreSQL"}},
                {"id": "api", "type": "container", "label": "API", "position": {"x": 400, "y": 0}, "data": {"tech": "Rust"}}
            ],
            "edges": [{"id": "e", "source": "api", "target": "db", "type": "request", "label": "reads"}]
        }))
        .unwrap();
        let (buf, _) = render(d, 120, 40);
        let s = text(&buf);
        assert!(s.contains(logos::tech("postgresql").unwrap()), "the Postgres logo\n{s}");
        assert!(s.contains(logos::tech("rust").unwrap()), "the Rust logo\n{s}");
        assert!(s.contains("Orders") && s.contains("API"), "{s}");
        assert!(s.contains("reads"), "the edge's label\n{s}");
        assert!(s.contains('◀'), "the head points at the database\n{s}");
        // The database's curved top: braille dots.
        assert!(s.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "{s}");
    }

    #[test]
    fn an_ascii_theme_draws_in_ascii() {
        let d: Diagram = serde_json::from_value(serde_json::json!({
            "title": "t", "kind": "c4-container",
            "nodes": [
                {"id": "db", "type": "database", "label": "Orders", "position": {"x": 0, "y": 0}, "data": {"tech": "PostgreSQL"}},
                {"id": "api", "type": "container", "label": "API", "position": {"x": 400, "y": 0}, "data": {"tech": "Rust"}}
            ],
            "edges": [{"id": "e", "source": "api", "target": "db", "type": "request", "label": "reads"}]
        }))
        .unwrap();
        let t = Theme::builtin("phosphor").unwrap();
        assert!(t.icons == Icons::Ascii);
        let mut doc = Doc::new(Some("x".into()), d);
        doc.fit(120, 40);
        let area = Rect::new(0, 0, 120, 40);
        let mut buf = Buffer::empty(area);
        draw(&t, &doc, area, &mut buf, 0.);
        let s = text(&buf);
        assert!(s.contains("Orders") && s.contains("reads") && s.contains('<'), "{s}");
        // Text in the boxes may be any language; the drawing itself is ASCII.
        let drawn: String = s.chars().filter(|c| !c.is_alphanumeric()).collect();
        assert!(drawn.is_ascii(), "{s}");
    }

    #[test]
    fn a_class_shows_its_compartments() {
        let d: Diagram = serde_json::from_value(serde_json::json!({
            "title": "t", "kind": "uml-class",
            "nodes": [{"id": "c", "type": "class", "label": "Order", "position": {"x": 0, "y": 0},
                "data": {"attributes": [{"name": "id", "type": "Uuid", "visibility": "+"}, {"name": "total", "type": "Money", "visibility": "+"}], "methods": [{"name": "pay", "visibility": "+"}]}}],
            "edges": []
        }))
        .unwrap();
        let (buf, _) = render(d, 80, 40);
        let s = text(&buf);
        for want in ["Order", "id", "Uuid", "total", "Money", "pay"] {
            assert!(s.contains(want), "{want}\n{s}");
        }
        assert!(s.contains('├') && s.contains('┤'), "a compartment line joins the sides\n{s}");
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::core::diagram::Doc;
    use cosmo_core::diagrams::Diagram;

    /// How long a frame of each diagram in `$DIAGRAM_DUMP` takes: the
    /// first, the next (cached) and one while a box is dragged.
    #[test]
    #[ignore]
    fn frames() {
        let Some(dir) = std::env::var_os("DIAGRAM_DUMP") else { return };
        let t = Theme::builtin("orbit").unwrap();
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let p = f.path();
            if p.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let d: Diagram = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let mut doc = Doc::new(Some("x".into()), d);
            doc.fit(200, 60);
            let area = Rect::new(0, 0, 200, 60);
            let frame = |doc: &Doc| {
                let mut buf = Buffer::empty(area);
                let at = std::time::Instant::now();
                draw(&t, doc, area, &mut buf, 0.);
                at.elapsed().as_secs_f64() * 1000.
            };
            let (cold, warm) = (frame(&doc), frame(&doc));
            // Drag the first node that is not a frame a few cells.
            let mut drag = 0.;
            if let Some(n) = doc.d.nodes.iter().find(|n| !diagrams::is_container(n)).cloned() {
                let r = doc.node_cells(&n);
                doc.press(r.x + 1, r.y + 1);
                for k in 1..=5 {
                    doc.drag_to(r.x + 1 + k * 2, r.y + 1);
                    drag += frame(&doc);
                }
                doc.release();
                drag /= 5.;
            }
            let none = |_: &diagrams::Node| None;
            let build = |fast: bool| {
                let at = std::time::Instant::now();
                for _ in 0..5 {
                    std::hint::black_box(diagrams::scene::build(&doc.d, &diagrams::scene::Opts { fast, pack_icon: &none }));
                }
                at.elapsed().as_secs_f64() * 1000. / 5.
            };
            eprintln!("  routed build {:6.2} ms, fast build {:6.2} ms", build(false), build(true));
            eprintln!("{:<22} {:>6} B  first {cold:6.2} ms  next {warm:6.2} ms  dragging {drag:6.2} ms", p.file_name().unwrap().to_string_lossy(), std::fs::metadata(&p).unwrap().len());
        }
    }
}
