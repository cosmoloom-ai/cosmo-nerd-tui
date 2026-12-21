//! Editing a diagram in cells: the drawing is Cosmo's diagram format (the
//! app opens what the TUI saves, and back), positions are the app's pixels;
//! a [`View`] maps them to terminal cells. Nodes are picked, dragged,
//! added, renamed, connected and deleted here; the UI only draws.

use cosmo_core::diagrams::layout::{self, Rect};
use cosmo_core::diagrams::scene::{self, EdgeStyle, Prim, Scene};
use cosmo_core::diagrams::{self, Diagram, Edge, Kind, Node, Pos};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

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
    /// The most a diagram is zoomed out to fit when opened: past this a
    /// card's title no longer fits its box (zooming out goes further).
    pub const READABLE: f32 = 8.;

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

    /// `extent` in `cols × rows`: all of it, centred, when it can be read
    /// so; else at the most a card can still be read, from its top left.
    pub fn fit(extent: &Rect, cols: u16, rows: u16) -> View {
        let (cols, rows) = (cols.max(10) as f32, rows.max(5) as f32);
        let margin = 2.;
        let sx = extent.w.max(1.) / (cols - margin * 2.).max(1.);
        let sy = extent.h.max(1.) / ((rows - margin * 2.).max(1.) * 2.);
        let all = sx.max(sy);
        let scale = all.clamp(Self::MIN_SCALE, Self::READABLE);
        let (mut ox, mut oy) = (extent.x + extent.w / 2. - cols / 2. * scale, extent.y + extent.h / 2. - rows / 2. * scale * 2.);
        if all > Self::READABLE {
            ox = extent.x - margin * scale;
            oy = extent.y - margin * scale * 2.;
        }
        View { ox, oy, scale }
    }

    /// The cell a drawing point falls in.
    pub fn cell_of(self, x: f32, y: f32) -> (i32, i32) {
        (((x - self.ox) / self.scale).floor() as i32, ((y - self.oy) / self.row_px()).floor() as i32)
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
    art: RefCell<Art>,
}

/// The desktop app's drawing of the open diagram ([`scene::build`]), made
/// again only when the diagram changed: the whole scene (its edge routes
/// and label places) and, per node, the node alone at the origin (its
/// shapes, text and icon), kept while only its place changes.
#[derive(Default)]
struct Art {
    key: u64,
    scene: Option<Rc<Scene>>,
    nodes: HashMap<String, (u64, Rc<NodeArt>)>,
}

/// A node as the desktop draws it, its box's top left at (0, 0).
pub struct NodeArt {
    pub prims: Vec<Prim>,
    pub w: f32,
    pub h: f32,
}

/// An edge in cells: the desktop's route on the cell grid, how it is
/// drawn (heads, dashes, colour) and its label's cell.
pub struct EdgeCells {
    pub id: String,
    pub path: Vec<(i32, i32)>,
    pub style: EdgeStyle,
    pub label: Option<((i32, i32), String, i32)>,
}

fn hash_of<T: serde::Serialize>(v: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(v).unwrap_or_default().hash(&mut h);
    h.finish()
}

impl Doc {
    /// Open `d` (nodes without a position are placed first).
    pub fn new(key: Option<String>, d: Diagram) -> Doc {
        let missing = d.nodes.iter().any(|n| n.position.is_none());
        let d = if missing { layout::place_missing(&d) } else { d };
        Doc { key, d, view: View::default(), pick: Pick::None, linking: None, dirty: missing, undo: vec![], redo: vec![], drag: None, art: RefCell::default() }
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
        // What is drawn: a sequence diagram places its participants itself.
        let e = self.scene().extent;
        let e = if e.w > 0. && e.h > 0. { e } else { layout::extent(&self.d) };
        self.view = View::fit(&e, cols, rows);
    }

    pub fn node_cells(&self, n: &Node) -> CellRect {
        // A sequence diagram places its participants itself.
        if self.kind() == Kind::UmlSequence
            && let Some(r) = self.scene().box_of(&n.id)
        {
            return self.view.cells(&r);
        }
        self.view.cells(&layout::box_of(n))
    }

    /// The desktop's drawing of the diagram. Routed around the boxes while
    /// one is dragged too (the desktop draws straight lines then): only the
    /// edges the moved box is in the way of change, and nothing jumps when
    /// it is let go. A few milliseconds on a large diagram.
    pub fn scene(&self) -> Rc<Scene> {
        let key = hash_of(&self.d);
        let mut art = self.art.borrow_mut();
        if art.key != key || art.scene.is_none() {
            let none = |_: &Node| None;
            let s = scene::build(&self.d, &scene::Opts { fast: false, pack_icon: &none });
            art.scene = Some(Rc::new(s));
            art.key = key;
        }
        art.scene.clone().unwrap_or_default()
    }

    /// A node as the desktop draws it, at the origin.
    pub fn node_art(&self, n: &Node) -> Rc<NodeArt> {
        let mut at0 = n.clone();
        at0.position = Some(Pos { x: 0., y: 0. });
        let key = hash_of(&at0);
        let mut art = self.art.borrow_mut();
        if let Some((k, a)) = art.nodes.get(&n.id)
            && *k == key
        {
            return a.clone();
        }
        let b = layout::box_of(&at0);
        let one = Diagram { nodes: vec![at0], edges: vec![], ..self.d.clone() };
        let none = |_: &Node| None;
        let s = scene::build(&one, &scene::Opts { fast: true, pack_icon: &none });
        let a = Rc::new(NodeArt { prims: s.items, w: b.w, h: b.h });
        art.nodes.insert(n.id.clone(), (key, a.clone()));
        a
    }

    /// Every edge on the cell grid along the desktop's route: from just
    /// outside its source box to just outside its target box.
    pub fn edge_cells(&self) -> Vec<EdgeCells> {
        let s = self.scene();
        let v = self.view;
        let rect = |id: &str| self.d.node(id).map(|n| self.node_cells(n));
        let mut out = vec![];
        for (e, rt) in self.d.edges.iter().zip(&s.routes) {
            let (Some(a), Some(b)) = (rect(&e.source), rect(&e.target)) else { continue };
            let pts: Vec<(f32, f32)> = if rt.curve && rt.pts.len() == 4 {
                (0..=16).map(|i| bezier(&rt.pts, i as f32 / 16.)).collect()
            } else {
                rt.pts.clone()
            };
            // A run that rounding moved one cell off the one before goes on
            // in line with it (no one-cell jogs).
            let mut cells: Vec<(i32, i32)> = pts.iter().map(|p| v.cell_of(p.0, p.1)).collect();
            for i in 1..cells.len() {
                let (a, b) = (cells[i - 1], cells[i]);
                if (b.0 - a.0).abs() == 1 && (b.1 - a.1).abs() >= 2 {
                    cells[i].0 = a.0;
                } else if (b.1 - a.1).abs() == 1 && (b.0 - a.0).abs() >= 2 {
                    cells[i].1 = a.1;
                }
            }
            let mut path = vec![];
            for w in cells.windows(2) {
                line(&mut path, w[0], w[1]);
            }
            path.dedup();
            attach(&mut path, &a, &b);
            if path.is_empty() {
                continue;
            }
            let style = scene::edge_style(&self.d, e, None);
            let text = rt.label.clone().or_else(|| style.label.clone()).filter(|l| !l.trim().is_empty());
            let label = match (text, rt.label_at) {
                (Some(t), Some(at)) => Some((v.cell_of(at.0, at.1), t.replace('\n', " "), ((rt.label_size.0 / v.scale).round() as i32).max(16))),
                (Some(t), None) => Some((path[path.len() / 2], t, 18)),
                _ => None,
            };
            out.push(EdgeCells { id: e.id.clone(), path, style, label });
        }
        out
    }

    /// Nodes in drawing order: frames (containers) first, so boxes sit on them.
    pub fn draw_order(&self) -> Vec<&Node> {
        // Frames under boxes; the picked one (the one dragged) over the rest.
        let picked = |n: &Node| matches!(&self.pick, Pick::Node(id) if *id == n.id);
        let mut v: Vec<&Node> = self.d.nodes.iter().collect();
        v.sort_by_key(|n| (!diagrams::is_container(n), picked(n)));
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

    /// Every edge's path in cells (as drawn: [`Doc::edge_cells`]).
    pub fn edge_paths(&self) -> Vec<(String, Vec<(i32, i32)>)> {
        self.edge_cells().into_iter().map(|e| (e.id, e.path)).collect()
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

    /// The drawing as an agent changed it: one undo step back to what it
    /// was. `saved`: it is the file already (read from it), else it is
    /// written soon.
    pub fn replace(&mut self, d: Diagram, saved: bool) {
        let missing = d.nodes.iter().any(|n| n.position.is_none());
        let d = if missing { layout::place_missing(&d) } else { d };
        self.undo.push(std::mem::replace(&mut self.d, d));
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = !saved || missing;
        self.linking = None;
        self.forget_missing();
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

/// A point of a cubic Bézier `[p0, c1, c2, p3]`.
fn bezier(p: &[(f32, f32)], t: f32) -> (f32, f32) {
    let u = 1. - t;
    let (a, b, c, d) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
    (a * p[0].0 + b * p[1].0 + c * p[2].0 + d * p[3].0, a * p[0].1 + b * p[1].1 + c * p[2].1 + d * p[3].1)
}

/// A route on the cell grid made to meet its boxes: no cell inside
/// either, and its ends next to them (rounding may leave a cell between).
fn attach(path: &mut Vec<(i32, i32)>, a: &CellRect, b: &CellRect) {
    let inside = |r: &CellRect, p: (i32, i32)| r.contains(p.0, p.1);
    let start = path.iter().position(|&p| !inside(a, p)).unwrap_or(path.len());
    path.drain(..start);
    while path.last().is_some_and(|&p| inside(b, p)) {
        path.pop();
    }
    if path.is_empty() {
        return;
    }
    let next_to = |r: &CellRect, (x, y): (i32, i32)| !inside(r, (x, y)) && ((x >= r.x && x < r.x + r.w && (y == r.y - 1 || y == r.y + r.h)) || (y >= r.y && y < r.y + r.h && (x == r.x - 1 || x == r.x + r.w)));
    // Grow an end towards its box, the way the path goes there.
    let grow = |path: &mut Vec<(i32, i32)>, r: &CellRect, at_start: bool| {
        for _ in 0..2 {
            let n = path.len();
            let end = if at_start { path[0] } else { path[n - 1] };
            if next_to(r, end) {
                return;
            }
            let toward = |c: i32, lo: i32, hi: i32| if c < lo { 1 } else if c >= hi { -1 } else { 0 };
            let (dx, dy) = (toward(end.0, r.x, r.x + r.w), toward(end.1, r.y, r.y + r.h));
            // One axis at a time: the one still off the box.
            let step = if dx != 0 && (dy == 0 || (end.1 >= r.y && end.1 < r.y + r.h)) { (dx, 0) } else { (0, dy) };
            let p = (end.0 + step.0, end.1 + step.1);
            if step == (0, 0) || inside(r, p) {
                return;
            }
            if at_start { path.insert(0, p) } else { path.push(p) }
        }
    };
    grow(path, a, true);
    grow(path, b, false);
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
    fn edges_take_the_same_way_every_frame() {
        // A grid of boxes and edges across it: many detours of equal cost.
        let mut d = doc();
        d.d.nodes.clear();
        d.d.edges.clear();
        let mut ids = vec![];
        for i in 0..9 {
            ids.push(d.add_node("container", &format!("box {i}"), 2 + (i % 3) * 22, 2 + (i / 3) * 8));
        }
        for (a, b) in [(0, 8), (2, 6), (1, 7), (3, 5), (0, 5), (6, 2)] {
            d.connect(&ids[a], &ids[b]);
        }
        let first = d.edge_paths();
        for _ in 0..30 {
            assert_eq!(d.edge_paths(), first);
        }
    }

    #[test]
    fn letting_go_of_a_box_leaves_the_edges_as_they_were_while_dragged() {
        let mut d = doc();
        let n = d.d.nodes[0].clone();
        let (c, r) = d.node_cells(&n).center();
        d.press(c, r);
        d.drag_to(c + 6, r + 2);
        let held = d.edge_paths();
        d.release();
        assert_eq!(d.edge_paths(), held);
    }

    #[test]
    fn a_drawing_from_elsewhere_is_one_undo_step_and_gets_places() {
        let mut d = doc();
        let before = d.d.clone();
        let mut next = d.d.clone();
        next.nodes[0].label = "Renamed".into();
        let mut added = next.nodes[0].clone();
        added.id = "new-box".into();
        added.position = None;
        next.nodes.push(added);
        d.replace(next, true);
        assert_eq!(d.d.nodes[0].label, "Renamed");
        assert!(d.d.nodes.iter().all(|n| n.position.is_some()), "a box without a place gets one");
        assert!(d.dirty, "the places it got are to be saved");
        assert!(d.undo());
        assert_eq!(d.d, before);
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
