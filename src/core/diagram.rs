//! Editing a diagram in cells: the drawing is Cosmo's diagram format (the
//! app opens what the TUI saves, and back), positions are the app's pixels;
//! a [`View`] maps them to terminal cells. Nodes are picked, dragged,
//! added, renamed, connected and deleted here; the UI only draws.

use cosmo_core::diagrams::layout::{self, Rect};
use cosmo_core::diagrams::{self, Diagram, Edge, Kind, Node, Pos};
use std::collections::{HashMap, HashSet};

/// Most undo steps kept.
const UNDO: usize = 100;
/// Positions snap to this many pixels.
const SNAP: f32 = 10.;

/// How the drawing's pixels land on cells. A cell is about twice as high as
/// it is wide, so a row covers twice the pixels of a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The drawing's pixel at the view's top-left cell.
    pub ox: f32,
    pub oy: f32,
    /// Pixels per column (rows: twice that).
    pub scale: f32,
}

impl Default for View {
    fn default() -> Self {
        View { ox: 0., oy: 0., scale: 10. }
    }
}

/// A box in cells, relative to the view (may lie partly outside it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl CellRect {
    pub fn contains(&self, col: i32, row: i32) -> bool {
        col >= self.x && col < self.x + self.w && row >= self.y && row < self.y + self.h
    }

    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

impl View {
    pub const MIN_SCALE: f32 = 3.;
    pub const MAX_SCALE: f32 = 40.;

    pub fn row_px(&self) -> f32 {
        self.scale * 2.
    }

    pub fn to_cell(self, x: f32, y: f32) -> (i32, i32) {
        (((x - self.ox) / self.scale).round() as i32, ((y - self.oy) / self.row_px()).round() as i32)
    }

    pub fn to_px(self, col: i32, row: i32) -> (f32, f32) {
        (self.ox + col as f32 * self.scale, self.oy + row as f32 * self.row_px())
    }

    /// A drawing box as cells: at least 3 × 3 so a label and a frame fit.
    pub fn cells(&self, r: &Rect) -> CellRect {
        let (x, y) = self.to_cell(r.x, r.y);
        let w = ((r.w / self.scale).round() as i32).max(3);
        let h = ((r.h / self.row_px()).round() as i32).max(3);
        CellRect { x, y, w, h }
    }

    /// The whole of `extent` in `cols × rows`, centred, at a scale in range.
    pub fn fit(extent: &Rect, cols: u16, rows: u16) -> View {
        let (cols, rows) = (cols.max(10) as f32, rows.max(5) as f32);
        let margin = 2.;
        let sx = extent.w.max(1.) / (cols - margin * 2.).max(1.);
        let sy = extent.h.max(1.) / ((rows - margin * 2.).max(1.) * 2.);
        let scale = sx.max(sy).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        let ox = extent.x + extent.w / 2. - cols / 2. * scale;
        let oy = extent.y + extent.h / 2. - rows / 2. * scale * 2.;
        View { ox, oy, scale }
    }

    /// Zoom by `factor` keeping the drawing point under (`col`, `row`) still.
    pub fn zoom(&mut self, factor: f32, col: i32, row: i32) {
        let (px, py) = self.to_px(col, row);
        self.scale = (self.scale / factor).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        self.ox = px - col as f32 * self.scale;
        self.oy = py - row as f32 * self.row_px();
    }

    pub fn pan(&mut self, cols: i32, rows: i32) {
        self.ox += cols as f32 * self.scale;
        self.oy += rows as f32 * self.row_px();
    }
}

/// What is picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    None,
    Node(String),
    Edge(String),
}

/// A node being dragged: where in it the pointer took it.
#[derive(Clone, Debug, PartialEq)]
struct Drag {
    id: String,
    grab: (f32, f32),
    before: Diagram,
    moved: bool,
}

/// An open diagram.
pub struct Doc {
    /// Where it is saved (`None`: not yet).
    pub key: Option<String>,
    pub d: Diagram,
    pub view: View,
    pub pick: Pick,
    /// The node a connection starts from (`c`, then pick the target).
    pub linking: Option<String>,
    pub dirty: bool,
    undo: Vec<Diagram>,
    redo: Vec<Diagram>,
    drag: Option<Drag>,
}

impl Doc {
    /// Open `d` (nodes without a position are placed first).
    pub fn new(key: Option<String>, d: Diagram) -> Doc {
        let missing = d.nodes.iter().any(|n| n.position.is_none());
        let d = if missing { layout::place_missing(&d) } else { d };
        Doc { key, d, view: View::default(), pick: Pick::None, linking: None, dirty: missing, undo: vec![], redo: vec![], drag: None }
    }

    /// A new diagram of `kind` (two connected boxes; a free canvas starts empty).
    pub fn blank(kind: Kind, title: &str) -> Doc {
        let d = if kind == Kind::Freeform { diagrams::empty_canvas(title) } else { layout::arrange_all(&diagrams::blank(kind, title)) };
        let mut doc = Doc::new(None, d);
        doc.dirty = true;
        doc
    }

    pub fn kind(&self) -> Kind {
        self.d.kind()
    }

    /// Fit the drawing in `cols × rows`.
    pub fn fit(&mut self, cols: u16, rows: u16) {
        self.view = View::fit(&layout::extent(&self.d), cols, rows);
    }

    pub fn node_cells(&self, n: &Node) -> CellRect {
        self.view.cells(&layout::box_of(n))
    }

    /// Nodes in drawing order: frames (containers) first, so boxes sit on them.
    pub fn draw_order(&self) -> Vec<&Node> {
        let mut v: Vec<&Node> = self.d.nodes.iter().collect();
        v.sort_by_key(|n| !diagrams::is_container(n));
        v
    }

    /// The node under a cell: the topmost (a box before the frame around it).
    pub fn node_at(&self, col: i32, row: i32) -> Option<String> {
        self.draw_order().into_iter().rev().find(|n| self.node_cells(n).contains(col, row)).map(|n| n.id.clone())
    }

    /// The edge whose path passes through a cell.
    pub fn edge_at(&self, col: i32, row: i32) -> Option<String> {
        self.edge_paths().into_iter().find(|(_, p)| on_path(p, col, row)).map(|(id, _)| id)
    }

    /// Every edge's path in cells, routed around the other boxes and, where
    /// it can, beside the edges routed before it.
    pub fn edge_paths(&self) -> Vec<(String, Vec<(i32, i32)>)> {
        let rects: HashMap<&str, (CellRect, bool)> = self.d.nodes.iter().map(|n| (n.id.as_str(), (self.node_cells(n), diagrams::is_container(n)))).collect();
        let mut used = HashSet::new();
        let mut out = vec![];
        for e in &self.d.edges {
            let (Some(&(a, _)), Some(&(b, _))) = (rects.get(e.source.as_str()), rects.get(e.target.as_str())) else { continue };
            // Frames are not in the way: edges go into them.
            let obstacles: Vec<CellRect> = rects.iter().filter(|(id, (_, frame))| !frame && **id != e.source && **id != e.target).map(|(_, (r, _))| *r).collect();
            let path = route(&a, &b, &obstacles, &used);
            used.extend(path.iter().copied());
            out.push((e.id.clone(), path));
        }
        out
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.d.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.d, prev));
        self.dirty = true;
        self.forget_missing();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.d, next));
        self.dirty = true;
        self.forget_missing();
        true
    }

    fn forget_missing(&mut self) {
        let gone = match &self.pick {
            Pick::Node(id) => self.d.node(id).is_none(),
            Pick::Edge(id) => self.d.edge(id).is_none(),
            Pick::None => false,
        };
        if gone {
            self.pick = Pick::None;
        }
    }

    /// The node types this kind of diagram takes (the first is the default).
    pub fn node_types(&self) -> &'static [&'static str] {
        self.kind().rules().0
    }

    pub fn edge_types(&self) -> &'static [&'static str] {
        self.kind().rules().1
    }

    /// Add a node of `node_type` with `label`, its top-left at cell
    /// (`col`, `row`). Returns its id (it is picked).
    pub fn add_node(&mut self, node_type: &str, label: &str, col: i32, row: i32) -> String {
        self.checkpoint();
        let taken = self.d.taken_ids();
        let id = diagrams::unique_id(if label.trim().is_empty() { node_type } else { label }, &taken);
        let (x, y) = self.view.to_px(col, row);
        let mut n = Node { id: id.clone(), node_type: node_type.into(), label: label.trim().into(), position: Some(Pos { x: snap(x), y: snap(y) }), ..Default::default() };
        diagrams::size::seed_data(&mut n);
        self.d.nodes.push(n);
        self.pick = Pick::Node(id.clone());
        id
    }

    /// Rename the picked node or edge.
    pub fn rename(&mut self, text: &str) -> bool {
        match self.pick.clone() {
            Pick::Node(id) => {
                if self.d.node(&id).is_none_or(|n| n.label == text) {
                    return false;
                }
                self.checkpoint();
                if let Some(n) = self.d.node_mut(&id) {
                    n.label = text.to_string();
                }
                true
            }
            Pick::Edge(id) => {
                let label = (!text.trim().is_empty()).then(|| text.to_string());
                if self.d.edge(&id).is_none_or(|e| e.label == label) {
                    return false;
                }
                self.checkpoint();
                if let Some(e) = self.d.edges.iter_mut().find(|e| e.id == id) {
                    e.label = label;
                }
                true
            }
            Pick::None => false,
        }
    }

    /// The picked thing's text.
    pub fn picked_label(&self) -> Option<String> {
        match &self.pick {
            Pick::Node(id) => self.d.node(id).map(|n| n.label.clone()),
            Pick::Edge(id) => self.d.edge(id).map(|e| e.label().to_string()),
            Pick::None => None,
        }
    }

    /// Delete the picked node (with its edges, and out of any frame) or edge.
    pub fn delete_picked(&mut self) -> bool {
        match std::mem::take(&mut self.pick) {
            Pick::Node(id) => {
                self.checkpoint();
                self.d.nodes.retain(|n| n.id != id);
                self.d.edges.retain(|e| e.source != id && e.target != id);
                for n in self.d.nodes.iter_mut() {
                    if let Some(c) = n.data.contains.as_mut() {
                        c.retain(|x| *x != id);
                    }
                }
                true
            }
            Pick::Edge(id) => {
                self.checkpoint();
                self.d.edges.retain(|e| e.id != id);
                true
            }
            Pick::None => false,
        }
    }

    /// Connect `from` to `to` with the kind's first edge type (a second
    /// edge between the same two in the same direction is not added).
    pub fn connect(&mut self, from: &str, to: &str) -> Option<String> {
        if from == to || self.d.node(from).is_none() || self.d.node(to).is_none() {
            return None;
        }
        if self.d.edges.iter().any(|e| e.source == from && e.target == to) {
            return None;
        }
        self.checkpoint();
        let mut taken: HashSet<String> = self.d.edges.iter().map(|e| e.id.clone()).collect();
        taken.extend(self.d.taken_ids());
        let id = diagrams::unique_id(&format!("{from}-{to}"), &taken);
        let edge_type = self.edge_types()[0];
        self.d.edges.push(Edge { id: id.clone(), source: from.into(), target: to.into(), edge_type: edge_type.into(), ..Default::default() });
        self.pick = Pick::Edge(id.clone());
        Some(id)
    }

    /// Change the picked node's or edge's type to the next one the kind takes.
    pub fn cycle_type(&mut self) -> Option<String> {
        match self.pick.clone() {
            Pick::Node(id) => {
                let types = self.node_types();
                let cur = self.d.node(&id)?.node_type.clone();
                let next = types[(types.iter().position(|t| *t == cur).map_or(0, |i| i + 1)) % types.len()];
                self.checkpoint();
                let n = self.d.node_mut(&id)?;
                n.node_type = next.into();
                diagrams::size::seed_data(n);
                Some(next.into())
            }
            Pick::Edge(id) => {
                let types = self.edge_types();
                let cur = self.d.edge(&id)?.edge_type.clone();
                let next = types[(types.iter().position(|t| *t == cur).map_or(0, |i| i + 1)) % types.len()];
                self.checkpoint();
                self.d.edges.iter_mut().find(|e| e.id == id)?.edge_type = next.into();
                Some(next.into())
            }
            Pick::None => None,
        }
    }

    /// Move the picked node by whole cells.
    pub fn nudge(&mut self, cols: i32, rows: i32) -> bool {
        let Pick::Node(id) = self.pick.clone() else { return false };
        self.checkpoint();
        let (dx, dy) = (cols as f32 * self.view.scale, rows as f32 * self.view.row_px());
        self.move_node(&id, dx, dy);
        true
    }

    fn move_node(&mut self, id: &str, dx: f32, dy: f32) {
        // A frame takes its members along.
        let mut ids = vec![id.to_string()];
        if let Some(n) = self.d.node(id)
            && diagrams::is_container(n)
        {
            ids.extend(diagrams::members_of(&self.d, id));
        }
        for i in ids {
            if let Some(n) = self.d.node_mut(&i) {
                let p = n.position.unwrap_or_default();
                n.position = Some(Pos { x: snap(p.x + dx), y: snap(p.y + dy) });
            }
        }
    }

    // ---- the mouse ------------------------------------------------------------------

    /// A press at a cell: picks what is there; on a node, starts dragging it.
    /// While linking, a node finishes the connection.
    pub fn press(&mut self, col: i32, row: i32) {
        if let Some(from) = self.linking.take() {
            if let Some(to) = self.node_at(col, row) {
                self.connect(&from, &to);
            }
            return;
        }
        match self.node_at(col, row) {
            Some(id) => {
                let n = self.d.node(&id).map(layout::box_of).unwrap_or_default();
                let (px, py) = self.view.to_px(col, row);
                self.drag = Some(Drag { id: id.clone(), grab: (px - n.x, py - n.y), before: self.d.clone(), moved: false });
                self.pick = Pick::Node(id);
            }
            None => {
                self.pick = self.edge_at(col, row).map(Pick::Edge).unwrap_or_default();
            }
        }
    }

    /// The pointer moved with the button held.
    pub fn drag_to(&mut self, col: i32, row: i32) -> bool {
        let Some(drag) = self.drag.as_mut() else { return false };
        let (px, py) = self.view.to_px(col, row);
        let id = drag.id.clone();
        let target = (snap(px - drag.grab.0), snap(py - drag.grab.1));
        let Some(cur) = self.d.node(&id).and_then(|n| n.position) else { return false };
        if (cur.x, cur.y) == target {
            return false;
        }
        drag.moved = true;
        self.move_node(&id, target.0 - cur.x, target.1 - cur.y);
        true
    }

    /// The button went up: a drag that moved becomes one undo step.
    pub fn release(&mut self) {
        if let Some(drag) = self.drag.take()
            && drag.moved
        {
            self.undo.push(drag.before);
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.dirty = true;
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Lay the whole drawing out again (the app's layout).
    pub fn arrange(&mut self) {
        self.checkpoint();
        self.d = layout::arrange_all(&self.d);
    }

    /// Pick the next node (`back`: previous), in drawing order.
    pub fn cycle_pick(&mut self, back: bool) {
        let ids: Vec<String> = self.d.nodes.iter().map(|n| n.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let cur = match &self.pick {
            Pick::Node(id) => ids.iter().position(|i| i == id),
            _ => None,
        };
        let next = match (cur, back) {
            (None, false) => 0,
            (None, true) => ids.len() - 1,
            (Some(i), false) => (i + 1) % ids.len(),
            (Some(i), true) => (i + ids.len() - 1) % ids.len(),
        };
        self.pick = Pick::Node(ids[next].clone());
    }

    /// Problems the app would flag (unknown ids, missing labels …).
    pub fn problems(&self) -> Vec<String> {
        self.d.problems()
    }
}

fn snap(v: f32) -> f32 {
    (v / SNAP).round() * SNAP
}

/// An orthogonal path from box `a` to box `b`: the cheapest of a few
/// shapes (straight-ish Z bends, L corners) and ports along each side.
/// Crossing a box costs most, then running along an edge already drawn
/// (`used`), then bends, then length.
pub fn route(a: &CellRect, b: &CellRect, obstacles: &[CellRect], used: &HashSet<(i32, i32)>) -> Vec<(i32, i32)> {
    let mut best: Option<(i32, Vec<(i32, i32)>)> = None;
    for pts in candidates(a, b, obstacles) {
        let mut path = vec![];
        for w in pts.windows(2) {
            line(&mut path, w[0], w[1]);
        }
        path.dedup();
        if path.is_empty() || path.iter().any(|&(x, y)| a.contains(x, y) || b.contains(x, y)) {
            continue;
        }
        let blocked = path.iter().filter(|&&(x, y)| obstacles.iter().any(|o| o.contains(x, y))).count() as i32;
        let shared = path.iter().filter(|c| used.contains(c)).count() as i32;
        let cost = blocked * 60 + shared * 8 + (pts.len() as i32 - 2) * 3 + path.len() as i32;
        if best.as_ref().is_none_or(|(c, _)| cost < *c) {
            best = Some((cost, path));
        }
    }
    best.map(|(_, p)| p).unwrap_or_else(|| {
        let mut p = vec![];
        line(&mut p, a.center(), b.center());
        p
    })
}

/// Corner points of the shapes worth trying.
fn candidates(a: &CellRect, b: &CellRect, obstacles: &[CellRect]) -> Vec<Vec<(i32, i32)>> {
    let mut out = vec![];
    // Ports: the side's middle, then a step or two either way.
    let rows = |r: &CellRect| -> Vec<i32> { port_offsets(r.h).into_iter().map(|o| r.y + r.h / 2 + o).collect() };
    let cols = |r: &CellRect| -> Vec<i32> { port_offsets(r.w).into_iter().map(|o| r.x + r.w / 2 + o).collect() };
    let right = b.x > a.x + a.w;
    let left = b.x + b.w < a.x;
    let below = b.y > a.y + a.h;
    let above = b.y + b.h < a.y;
    // Side to side, one vertical jog.
    if right || left {
        let (sx, tx) = if right { (a.x + a.w, b.x - 1) } else { (a.x - 1, b.x + b.w) };
        for ay in rows(a) {
            for by in rows(b) {
                for f in [2, 1, 3] {
                    let mid = sx + (tx - sx) * f / 4;
                    out.push(vec![(sx, ay), (mid, ay), (mid, by), (tx, by)]);
                }
            }
        }
    }
    // Top to bottom, one horizontal jog.
    if below || above {
        let (sy, ty) = if below { (a.y + a.h, b.y - 1) } else { (a.y - 1, b.y + b.h) };
        for ax in cols(a) {
            for bx in cols(b) {
                for f in [2, 1, 3] {
                    let mid = sy + (ty - sy) * f / 4;
                    out.push(vec![(ax, sy), (ax, mid), (bx, mid), (bx, ty)]);
                }
            }
        }
    }
    // Corners: out of a side, into the top or bottom (and the other way).
    if (right || left) && (below || above) {
        let sx = if right { a.x + a.w } else { a.x - 1 };
        let ty = if below { b.y - 1 } else { b.y + b.h };
        for ay in rows(a) {
            for bx in cols(b) {
                out.push(vec![(sx, ay), (bx, ay), (bx, ty)]);
            }
        }
        let sy = if below { a.y + a.h } else { a.y - 1 };
        let tx = if right { b.x - 1 } else { b.x + b.w };
        for ax in cols(a) {
            for by in rows(b) {
                out.push(vec![(ax, sy), (ax, by), (tx, by)]);
            }
        }
    }
    // Detours: out of a side, along a lane just past a box in the way, and
    // back in.
    let mut lanes_y: Vec<i32> = vec![a.y.min(b.y) - 2, (a.y + a.h).max(b.y + b.h) + 1];
    let mut lanes_x: Vec<i32> = vec![a.x.min(b.x) - 3, (a.x + a.w).max(b.x + b.w) + 2];
    for o in obstacles {
        lanes_y.extend([o.y - 1, o.y + o.h]);
        lanes_x.extend([o.x - 2, o.x + o.w + 1]);
    }
    if right || left {
        let (sx, tx, step) = if right { (a.x + a.w, b.x - 1, 1) } else { (a.x - 1, b.x + b.w, -1) };
        let (ay, by) = (a.y + a.h / 2, b.y + b.h / 2);
        for &ly in &lanes_y {
            out.push(vec![(sx, ay), (sx + step, ay), (sx + step, ly), (tx - step, ly), (tx - step, by), (tx, by)]);
        }
    }
    if below || above {
        let (sy, ty, step) = if below { (a.y + a.h, b.y - 1, 1) } else { (a.y - 1, b.y + b.h, -1) };
        let (ax, bx) = (a.x + a.w / 2, b.x + b.w / 2);
        for &lx in &lanes_x {
            out.push(vec![(ax, sy), (ax, sy + step), (lx, sy + step), (lx, ty - step), (bx, ty - step), (bx, ty)]);
        }
    }
    // Over or under both, for boxes side by side.
    for (ly, top) in [(a.y.min(b.y) - 2, true), ((a.y + a.h).max(b.y + b.h) + 1, false)] {
        let (sa, sb) = if top { (a.y - 1, b.y - 1) } else { (a.y + a.h, b.y + b.h) };
        out.push(vec![(a.x + a.w / 2, sa), (a.x + a.w / 2, ly), (b.x + b.w / 2, ly), (b.x + b.w / 2, sb)]);
    }
    out
}

/// Offsets from a side's middle that stay off its corners.
fn port_offsets(len: i32) -> Vec<i32> {
    let room = (len - 2) / 2 - 1;
    let mut v = vec![0];
    for k in 1..=room.clamp(0, 2) {
        v.push(-k);
        v.push(k);
    }
    v
}

/// The cells from `a` to `b`: across first, then down (one bend when they
/// are not in line).
fn line(out: &mut Vec<(i32, i32)>, a: (i32, i32), b: (i32, i32)) {
    let mut p = a;
    out.push(p);
    while p.0 != b.0 {
        p.0 += (b.0 - p.0).signum();
        out.push(p);
    }
    while p.1 != b.1 {
        p.1 += (b.1 - p.1).signum();
        out.push(p);
    }
}

fn on_path(p: &[(i32, i32)], col: i32, row: i32) -> bool {
    p.iter().any(|&(x, y)| x == col && y == row)
}

/// The diagram kinds, for "new diagram": (kind, name, short tag).
pub fn kinds() -> Vec<(Kind, String, &'static str)> {
    let mut v: Vec<(Kind, String, &'static str)> = Kind::ALL.iter().map(|k| (*k, cosmo_core::i18n::t(&k.key()), k.tag())).collect();
    // The free canvas first: the plainest start.
    v.sort_by_key(|(k, _, _)| *k != Kind::Freeform);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Doc {
        let mut d = Doc::blank(Kind::C4Container, "Test");
        d.fit(80, 30);
        d
    }

    #[test]
    fn a_blank_diagram_has_two_placed_boxes() {
        let d = doc();
        assert_eq!(d.d.nodes.len(), 2);
        assert!(d.d.nodes.iter().all(|n| n.position.is_some()));
        assert!(d.dirty, "a new diagram is not saved yet");
    }

    #[test]
    fn drag_moves_a_node_and_is_one_undo_step() {
        let mut d = doc();
        let n = d.d.nodes[0].clone();
        let r = d.node_cells(&n);
        let (c, row) = r.center();
        d.press(c, row);
        assert_eq!(d.pick, Pick::Node(n.id.clone()));
        assert!(d.drag_to(c + 5, row + 2));
        assert!(d.drag_to(c + 8, row + 3));
        d.release();
        let moved = d.d.node(&n.id).unwrap().position.unwrap();
        let was = n.position.unwrap();
        assert!(moved.x > was.x && moved.y > was.y, "{was:?} -> {moved:?}");
        assert_eq!(moved.x % SNAP, 0.);
        assert!(d.undo());
        assert_eq!(d.d.node(&n.id).unwrap().position, n.position, "one undo brings it back");
        assert!(d.redo());
        assert_eq!(d.d.node(&n.id).unwrap().position, Some(moved));
    }

    #[test]
    fn add_connect_rename_cycle_and_delete() {
        let mut d = doc();
        let before = d.d.nodes.len();
        let id = d.add_node("database", "Orders DB", 2, 2);
        assert_eq!(d.d.nodes.len(), before + 1);
        assert_eq!(d.d.node(&id).unwrap().label, "Orders DB");
        let first = d.d.nodes[0].id.clone();
        let e = d.connect(&first, &id).expect("an edge");
        assert_eq!(d.connect(&first, &id), None, "no duplicate edge");
        assert!(d.d.edge(&e).is_some());
        d.pick = Pick::Node(id.clone());
        assert!(d.rename("Orders"));
        assert_eq!(d.picked_label().as_deref(), Some("Orders"));
        let t = d.cycle_type().unwrap();
        assert_ne!(t, "database");
        assert!(d.delete_picked());
        assert!(d.d.node(&id).is_none());
        assert!(d.d.edge(&e).is_none(), "its edges go with it");
        assert!(d.problems().is_empty(), "{:?}", d.problems());
    }

    #[test]
    fn linking_mode_connects_on_the_next_press() {
        let mut d = doc();
        let (a, b) = (d.d.nodes[0].clone(), d.d.nodes[1].clone());
        d.d.edges.clear();
        d.linking = Some(b.id.clone());
        let (c, r) = d.node_cells(&a).center();
        d.press(c, r);
        assert!(d.d.edges.iter().any(|e| e.source == b.id && e.target == a.id));
        assert!(d.linking.is_none());
    }

    #[test]
    fn routes_reach_the_boxes_and_go_around_others() {
        let touches = |r: &CellRect, (x, y): (i32, i32)| !r.contains(x, y) && (x >= r.x - 1 && x <= r.x + r.w && y >= r.y - 1 && y <= r.y + r.h);
        let contiguous = |p: &[(i32, i32)]| p.windows(2).all(|w| (w[0].0 - w[1].0).abs() + (w[0].1 - w[1].1).abs() == 1);
        let a = CellRect { x: 0, y: 0, w: 10, h: 4 };
        let b = CellRect { x: 30, y: 0, w: 10, h: 4 };
        let p = route(&a, &b, &[], &HashSet::new());
        assert!(touches(&a, p[0]) && touches(&b, *p.last().unwrap()) && contiguous(&p), "{p:?}");
        assert!(p.iter().all(|c| c.1 == 2), "side by side: a straight line, {p:?}");
        // A box in between: the path goes around it.
        let wall = CellRect { x: 15, y: -2, w: 6, h: 8 };
        let p = route(&a, &b, &[wall], &HashSet::new());
        assert!(contiguous(&p) && !p.iter().any(|&(x, y)| wall.contains(x, y)), "{p:?}");
        // A second edge between the same sides keeps off the first (when
        // the sides are long enough for two ports).
        let (a, b) = (CellRect { h: 8, ..a }, CellRect { h: 8, ..b });
        let first: HashSet<(i32, i32)> = route(&a, &b, &[], &HashSet::new()).into_iter().collect();
        let p = route(&a, &b, &[], &first);
        assert!(p.iter().filter(|c| first.contains(c)).count() < p.len() / 2, "{p:?}");
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let mut v = View { ox: 100., oy: 50., scale: 10. };
        let before = v.to_px(20, 10);
        v.zoom(2., 20, 10);
        assert_eq!(v.scale, 5.);
        let after = v.to_px(20, 10);
        assert!((before.0 - after.0).abs() < 0.01 && (before.1 - after.1).abs() < 0.01);
    }

    #[test]
    fn every_kind_is_listed_with_a_name() {
        let k = kinds();
        assert_eq!(k.len(), Kind::ALL.len());
        assert_eq!(k[0].0, Kind::Freeform);
        assert!(k.iter().all(|(_, n, _)| !n.starts_with("dkind.")), "names come from Cosmo's locale");
    }
}
