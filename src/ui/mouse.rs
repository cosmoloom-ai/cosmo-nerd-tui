//! The mouse. Drawing records what each clickable place does; a click
//! looks up the last place drawn under it, so popups, drawn last, win.
//! The place under the pointer lights up.

use super::model::Tab;
use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Line;
use std::cell::{Cell, RefCell};

/// What a click does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Tab(Tab),
    Session(usize),
    Worktree(usize),
    /// A radar line: the file both worktrees change.
    Radar(usize),
    Diagram(usize),
    Screen(usize),
    /// A key hint (its id: "new", "switch" …): as if its key was pressed.
    Key(String),
    /// A command line to run (`fire`, `screen login` …).
    Run(String),
    /// The inspector's add buttons: a box of this type.
    AddNode(String),
    /// A question's answer.
    Answer(String),
    /// A command picked from the completion list.
    Complete(String),
    /// A row of the open menu.
    Item(usize),
    /// The terminal pane: clicks and the wheel go to the program in it.
    Pane,
    /// The diagram canvas.
    Canvas,
    /// A tree menu's branch mark: a click opens or closes it.
    Fold(usize),
    /// Around a menu: a click here closes it.
    Away,
    /// A sheet's list on the left (Project, Settings).
    Nav(usize),
    /// A sheet's row.
    Row(usize),
    /// A key at a sheet's foot: as if it was pressed.
    SheetKey(&'static str),
    /// Elsewhere in a sheet: the wheel moves the pick there.
    Sheet,
    /// A session's chat: the wheel scrolls it.
    Chat,
    /// The chat's model and effort: a click lists the others.
    ChatModel,
    ChatEffort,
    /// The bar under a diagram: a click goes into it.
    Ask,
    /// Where the bar sends: a click picks another place.
    AskTarget,
    /// The bar's send button.
    AskSend,
}

impl Act {
    /// Lights up under the pointer.
    pub fn button(&self) -> bool {
        !matches!(self, Act::Pane | Act::Canvas | Act::Away | Act::Sheet | Act::Chat | Act::Ask)
    }
}

/// The clickable places of the last frame, and where the pointer is.
#[derive(Default, Debug)]
pub struct Hits {
    list: RefCell<Vec<(Rect, Act)>>,
    pub pointer: Cell<Option<(u16, u16)>>,
}

impl Hits {
    pub fn clear(&self) {
        self.list.borrow_mut().clear();
    }

    pub fn add(&self, r: Rect, act: Act) {
        if r.width > 0 && r.height > 0 {
            self.list.borrow_mut().push((r, act));
        }
    }

    /// `line` as drawn from `row`'s left: each span whose act is given
    /// becomes a place (neighbours with the same act become one).
    pub fn spans(&self, row: Rect, line: &Line, acts: &[Option<Act>]) {
        let mut x = row.x;
        let mut run: Option<(u16, u16, Act)> = None;
        let flush = |run: &mut Option<(u16, u16, Act)>| {
            if let Some((x0, x1, a)) = run.take() {
                let r = Rect { x: x0, y: row.y, width: x1.saturating_sub(x0), height: 1 }.intersection(row);
                self.add(r, a);
            }
        };
        for (span, act) in line.spans.iter().zip(acts.iter().chain(std::iter::repeat(&None))) {
            let w = span.width() as u16;
            match (act, &mut run) {
                (Some(a), Some((_, x1, ra))) if ra == a && *x1 == x => *x1 = x + w,
                (Some(a), _) => {
                    flush(&mut run);
                    run = Some((x, x + w, a.clone()));
                }
                (None, _) => flush(&mut run),
            }
            x = x.saturating_add(w);
        }
        flush(&mut run);
    }

    /// The place at a cell, and its rectangle.
    /// Where `act` was drawn last (the first place).
    pub fn rect_of(&self, act: &Act) -> Option<Rect> {
        self.list.borrow().iter().find(|(_, a)| a == act).map(|(r, _)| *r)
    }

    pub fn at(&self, x: u16, y: u16) -> Option<(Rect, Act)> {
        self.list.borrow().iter().rev().find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom()).cloned()
    }

    /// Every place (tests).
    pub fn all(&self) -> Vec<(Rect, Act)> {
        self.list.borrow().clone()
    }

    /// The pointer is over something clickable.
    pub fn over_button(&self) -> bool {
        self.pointer.get().and_then(|(x, y)| self.at(x, y)).is_some_and(|(_, a)| a.button())
    }
}

/// Lights up the button under the pointer: its background a step towards
/// the selection colour, key caps in the accent.
pub fn paint_hover(t: &Theme, hits: &Hits, buf: &mut Buffer) {
    let Some((x, y)) = hits.pointer.get() else { return };
    let Some((r, act)) = hits.at(x, y) else { return };
    if !act.button() {
        return;
    }
    let (sel, accent, dim) = (t.c("selection").color(), t.c("accent").color(), t.c("dim").color());
    let lit = t.c("selection").mix(t.c("raised"), 0.35).color();
    let r = r.intersection(buf.area);
    for yy in r.top()..r.bottom() {
        for xx in r.left()..r.right() {
            if let Some(c) = buf.cell_mut((xx, yy)) {
                if c.bg == dim {
                    c.set_bg(accent);
                } else if c.bg != sel && c.bg != accent {
                    c.set_bg(lit);
                }
                if matches!(act, Act::Item(_) | Act::Complete(_)) {
                    c.modifier.insert(Modifier::BOLD);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::text::Span;

    #[test]
    fn spans_become_places_and_neighbours_merge() {
        let h = Hits::default();
        let line = Line::from(vec![Span::raw(" a "), Span::raw(" add  "), Span::raw(" x "), Span::raw(" delete  "), Span::raw("tail")]);
        let (a, x) = (Some(Act::Key("a".into())), Some(Act::Key("x".into())));
        h.spans(Rect::new(10, 3, 80, 1), &line, &[a.clone(), a, x.clone(), x]);
        let all = h.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], (Rect::new(10, 3, 9, 1), Act::Key("a".into())));
        assert_eq!(all[1], (Rect::new(19, 3, 12, 1), Act::Key("x".into())));
        assert_eq!(h.at(20, 3).map(|p| p.1), Some(Act::Key("x".into())));
        assert_eq!(h.at(40, 3), None);
        // The last drawn wins.
        h.add(Rect::new(0, 0, 100, 10), Act::Away);
        assert_eq!(h.at(20, 3).map(|p| p.1), Some(Act::Away));
    }
}
