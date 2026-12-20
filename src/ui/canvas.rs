//! A diagram drawn in cells: a dot grid, edges as box-drawing lines with
//! arrowheads, nodes as framed boxes with their type and label. The picked
//! node or edge takes the focus colour.

use super::widgets::{cut, fg, fill, on};
use crate::core::diagram::{CellRect, Doc, Pick};
use crate::theme::{Icons, Theme};
use cosmo_core::diagrams;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Draw `doc` in `area` (the view's top-left cell is the area's).
pub fn draw(t: &Theme, doc: &Doc, area: Rect, buf: &mut Buffer, secs: f64) {
    fill(buf, area, t, "bg");
    grid(t, doc, area, buf);
    let ascii = t.icons == Icons::Ascii;
    let paths = doc.edge_paths();
    let mut heads = vec![];
    for (id, path) in &paths {
        let Some(e) = doc.d.edge(id) else { continue };
        let picked = doc.pick == Pick::Edge(id.clone());
        let style = if picked { fg(t, "border_focus").add_modifier(Modifier::BOLD) } else { fg(t, "dim") };
        let dashed = matches!(e.edge_type.as_str(), "dependency" | "dashed" | "implementation" | "include" | "extend" | "subscribe");
        for (i, &(x, y)) in path.iter().enumerate() {
            let prev = i.checked_sub(1).map(|j| path[j]);
            let next = path.get(i + 1).copied();
            if next.is_none() {
                heads.push((x, y, arrow(prev, (x, y), ascii), style));
                continue;
            }
            put(buf, area, x, y, joint(prev, (x, y), next, ascii, dashed && i % 2 == 1), style);
        }
        if let Some(label) = e.label.as_deref().filter(|l| !l.is_empty()) {
            let (mx, my) = path[path.len() / 2];
            let text = format!(" {} ", cut(label, 18));
            put_str(buf, area, mx - text.width() as i32 / 2, my, &text, on(t, if picked { "accent" } else { "dim" }, "bg"));
        }
    }
    // Arrowheads over every line.
    for (x, y, ch, style) in heads {
        put(buf, area, x, y, ch, style);
    }
    for n in doc.draw_order() {
        let r = doc.node_cells(n);
        let picked = doc.pick == Pick::Node(n.id.clone());
        let linking = doc.linking.as_deref() == Some(n.id.as_str());
        node(t, n, r, picked, linking, area, buf, secs);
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
            put(buf, area, c, r, if t.icons == Icons::Ascii { "." } else { "·" }, style);
            gy += step;
        }
        gx += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn node(t: &Theme, n: &diagrams::Node, r: CellRect, picked: bool, linking: bool, area: Rect, buf: &mut Buffer, secs: f64) {
    let container = diagrams::is_container(n);
    let border = if linking {
        if ((secs * 3.) as u64).is_multiple_of(2) { "accent2" } else { "accent" }
    } else if picked {
        "border_focus"
    } else if container {
        "faint"
    } else {
        "border"
    };
    let set = match (picked, t.icons) {
        (true, Icons::Ascii) => ratatui::symbols::border::Set { top_left: "#", top_right: "#", bottom_left: "#", bottom_right: "#", vertical_left: "#", vertical_right: "#", horizontal_top: "=", horizontal_bottom: "=" },
        (true, _) => crate::theme::Border::Thick.set(),
        (false, _) if !t.border.visible() => crate::theme::Border::Plain.set(),
        _ => t.border.set(),
    };
    // Boxes are outlines on the canvas (a filled cell around a line would
    // show a halo); the picked one gets a thick frame.
    let bg = "bg";
    let bs = on(t, border, bg);
    // Inside first.
    for y in r.y + 1..r.y + r.h - 1 {
        for x in r.x + 1..r.x + r.w - 1 {
            put(buf, area, x, y, " ", on(t, "fg", bg));
        }
    }
    let (x1, y1) = (r.x + r.w - 1, r.y + r.h - 1);
    for x in r.x + 1..x1 {
        put(buf, area, x, r.y, set.horizontal_top, bs);
        put(buf, area, x, y1, set.horizontal_bottom, bs);
    }
    for y in r.y + 1..y1 {
        put(buf, area, r.x, y, set.vertical_left, bs);
        put(buf, area, x1, y, set.vertical_right, bs);
    }
    put(buf, area, r.x, r.y, set.top_left, bs);
    put(buf, area, x1, r.y, set.top_right, bs);
    put(buf, area, r.x, y1, set.bottom_left, bs);
    put(buf, area, x1, y1, set.bottom_right, bs);
    let inner_w = (r.w - 4).max(0) as usize;
    // Type on the top edge, label in the middle.
    let tag = format!(" {} ", diagrams::size::type_name(&n.node_type));
    if inner_w > 4 {
        put_str(buf, area, r.x + 2, r.y, &cut(&tag, inner_w), fg(t, if picked { "accent" } else { "dim" }));
    }
    let label = cut(&n.label, inner_w.max(1));
    let ly = if container { r.y + 1 } else { r.y + r.h / 2 };
    let lx = if container { r.x + 2 } else { r.x + (r.w - label.width() as i32) / 2 };
    put_str(buf, area, lx, ly, &label, Style::default().fg(t.c("fg").color()).bg(t.c(bg).color()).add_modifier(Modifier::BOLD));
    if let Some(tech) = n.data.technology.as_deref().or(n.data.tech.as_deref())
        && r.h >= 5
        && !container
    {
        let s = cut(&format!("[{tech}]"), inner_w.max(1));
        put_str(buf, area, r.x + (r.w - s.width() as i32) / 2, ly + 1, &s, Style::default().fg(t.c("dim").color()).bg(t.c(bg).color()));
    }
}

fn joint(prev: Option<(i32, i32)>, at: (i32, i32), next: Option<(i32, i32)>, ascii: bool, gap: bool) -> &'static str {
    let dir = |a: (i32, i32), b: (i32, i32)| (b.0 - a.0, b.1 - a.1);
    let (p, n) = match (prev, next) {
        (Some(p), Some(n)) => (p, n),
        // The first cell: a line the way the path leaves.
        (None, Some(n)) => (( 2 * at.0 - n.0, 2 * at.1 - n.1), n),
        _ => return if ascii { "+" } else { "•" },
    };
    let (a, b) = (dir(p, at), dir(at, n));
    let horizontal = a.1 == 0 && b.1 == 0;
    let vertical = a.0 == 0 && b.0 == 0;
    if ascii {
        return if horizontal { "-" } else if vertical { "|" } else { "+" };
    }
    if horizontal {
        return if gap { "╌" } else { "─" };
    }
    if vertical {
        return if gap { "╎" } else { "│" };
    }
    // A bend: which two sides of the cell the line touches.
    let from = (-a.0, -a.1);
    let sides = [from, b];
    let has = |d: (i32, i32)| sides.contains(&d);
    match (has((0, -1)), has((0, 1)), has((-1, 0)), has((1, 0))) {
        (false, true, false, true) => "╭",
        (false, true, true, false) => "╮",
        (true, false, false, true) => "╰",
        (true, false, true, false) => "╯",
        _ => "┼",
    }
}

fn arrow(prev: Option<(i32, i32)>, at: (i32, i32), ascii: bool) -> &'static str {
    let Some(p) = prev else { return if ascii { "*" } else { "●" } };
    match (at.0 - p.0, at.1 - p.1, ascii) {
        (1, _, false) => "▶",
        (-1, _, false) => "◀",
        (_, 1, false) => "▼",
        (_, -1, false) => "▲",
        (1, _, true) => ">",
        (-1, _, true) => "<",
        (_, 1, true) => "v",
        _ => "^",
    }
}

fn put(buf: &mut Buffer, area: Rect, x: i32, y: i32, s: &str, style: Style) {
    if x < 0 || y < 0 || x >= area.width as i32 || y >= area.height as i32 {
        return;
    }
    if let Some(c) = buf.cell_mut((area.x + x as u16, area.y + y as u16)) {
        c.set_symbol(s);
        if let Some(f) = style.fg {
            c.set_fg(f);
        }
        if let Some(b) = style.bg {
            c.set_bg(b);
        }
        c.modifier = style.add_modifier;
    }
}

fn put_str(buf: &mut Buffer, area: Rect, x: i32, y: i32, s: &str, style: Style) {
    let mut cx = x;
    for ch in s.chars() {
        let w = ch.to_string().width().max(1) as i32;
        put(buf, area, cx, y, &ch.to_string(), style);
        cx += w;
    }
}
