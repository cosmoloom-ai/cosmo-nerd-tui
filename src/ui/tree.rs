//! Layout files: what goes where on the screen, as an indented tree with
//! one piece per line. The four built-in layouts are such files
//! (`layouts/` of this repository); yours go in `<config>/layouts/`, or in
//! a theme. See `docs/layouts.md`.
//!
//! ```text
//! column
//!   line 1 bg=surface
//!     segments
//!     tabs align=center room=70
//!     stats align=end
//!   row
//!     column 38 if width >= 110 else 32
//!       sessions
//!       worktrees 13 if height >= 26
//!     main
//!   status 1
//! ```
//!
//! A line is `piece [argument] [size] [option=value | flag]… [if condition
//! [else size]]`. A size is cells (`12`), at least cells (`8+`), a share
//! (`30%`), the rest (`*`), a weight (`2*`) or `auto` (as wide as it is).
//! A condition picks the size: when it does not hold the piece is hidden,
//! or takes the `else` size.

use super::model::{Model, Tab};
use super::pieces;
use crate::paths;
use crate::theme::Theme;
use anyhow::{Result, anyhow};
use ratatui::layout::Constraint;
use std::path::PathBuf;

/// The built-in layouts: (name, file).
pub const BUILTIN: &[(&str, &str)] = &[
    ("orbit", include_str!("../../layouts/orbit.layout")),
    ("cockpit", include_str!("../../layouts/cockpit.layout")),
    ("arcade", include_str!("../../layouts/arcade.layout")),
    ("zen", include_str!("../../layouts/zen.layout")),
];

/// The pieces that hold other pieces.
pub const CONTAINERS: &[&str] = &["column", "row", "layers", "line", "switch"];

/// How much room a piece takes along its container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Exactly this many cells.
    Len(u16),
    /// At least this many, and the rest (`8+`; `*` is `0+`).
    Min(u16),
    /// A share of the container (`30%`).
    Pct(u16),
    /// A weight among the other weights (`2*`).
    Fill(u16),
    /// As wide (or tall) as what it shows.
    Auto,
}

impl Size {
    pub fn parse(s: &str) -> Option<Size> {
        let s = s.trim();
        let num = |n: &str| n.parse::<u16>().ok();
        Some(match s {
            "*" | "fill" | "rest" => Size::Min(0),
            "auto" => Size::Auto,
            _ if s.ends_with('%') => Size::Pct(num(&s[..s.len() - 1])?.min(100)),
            _ if s.ends_with('+') => Size::Min(num(&s[..s.len() - 1])?),
            _ if s.ends_with('*') => Size::Fill(num(&s[..s.len() - 1])?.max(1)),
            _ => Size::Len(num(s)?),
        })
    }

    /// As a constraint; `auto` with what the piece measured.
    pub fn constraint(self, natural: Option<u16>) -> Constraint {
        match self {
            Size::Len(n) => Constraint::Length(n),
            Size::Min(n) => Constraint::Min(n),
            Size::Pct(p) => Constraint::Percentage(p),
            Size::Fill(w) => Constraint::Fill(w),
            Size::Auto => natural.map(Constraint::Length).unwrap_or(Constraint::Min(0)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Ge,
    Le,
    Gt,
    Lt,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(i64),
    Word(String),
}

/// When a piece shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    All(Vec<Cond>),
    Any(Vec<Cond>),
    Not(Box<Cond>),
    Cmp(String, Op, Val),
    /// A number above zero (`if radar`).
    Some(String),
    /// The theme has art in this slot.
    Art(String),
    Const(bool),
}

/// What a condition can ask about.
pub const VARS: &[(&str, &str)] = &[
    ("width", "the container's width"),
    ("height", "the container's height"),
    ("cols", "the screen's width"),
    ("rows", "the screen's height"),
    ("tab", "the open tab: sessions, code, diagrams, screens, project"),
    ("sessions", "how many sessions there are"),
    ("working", "sessions working"),
    ("needs", "sessions that need you"),
    ("worktrees", "worktrees"),
    ("radar", "places two worktrees change the same file"),
    ("diagrams", "diagrams"),
    ("screens", "screens"),
];

/// What a condition is asked against.
pub struct Ctx<'a> {
    pub t: &'a Theme,
    pub m: &'a Model,
    /// The container's size.
    pub w: u16,
    pub h: u16,
    /// The screen's.
    pub cols: u16,
    pub rows: u16,
}

impl Ctx<'_> {
    fn var(&self, name: &str) -> Option<Val> {
        let n = |v: usize| Some(Val::Num(v as i64));
        let m = self.m;
        match name {
            "width" => n(self.w as usize),
            "height" => n(self.h as usize),
            "cols" => n(self.cols as usize),
            "rows" => n(self.rows as usize),
            "tab" => Some(Val::Word(tab_id(m.tab).into())),
            "sessions" => n(m.sessions.len()),
            "working" => n(m.working()),
            "needs" => n(m.needs_you()),
            "worktrees" => n(m.worktrees.len()),
            "radar" => n(m.radar.len()),
            "diagrams" => n(m.diagrams.len()),
            "screens" => n(m.screens.len()),
            _ => None,
        }
    }
}

pub fn tab_id(t: Tab) -> &'static str {
    match t {
        Tab::Sessions => "sessions",
        Tab::Code => "code",
        Tab::Diagrams => "diagrams",
        Tab::Screens => "screens",
        Tab::Project => "project",
    }
}

impl Cond {
    pub fn eval(&self, c: &Ctx) -> bool {
        match self {
            Cond::All(v) => v.iter().all(|x| x.eval(c)),
            Cond::Any(v) => v.iter().any(|x| x.eval(c)),
            Cond::Not(x) => !x.eval(c),
            Cond::Const(b) => *b,
            Cond::Art(slot) => c.t.art(slot).is_some(),
            Cond::Some(v) => matches!(c.var(v), Some(Val::Num(n)) if n > 0),
            Cond::Cmp(v, op, want) => match (c.var(v), want) {
                (Some(Val::Num(a)), Val::Num(b)) => match op {
                    Op::Eq => a == *b,
                    Op::Ne => a != *b,
                    Op::Ge => a >= *b,
                    Op::Le => a <= *b,
                    Op::Gt => a > *b,
                    Op::Lt => a < *b,
                },
                (Some(Val::Word(a)), Val::Word(b)) => match op {
                    Op::Eq => a == *b,
                    Op::Ne => a != *b,
                    _ => false,
                },
                _ => false,
            },
        }
    }

    /// A condition as written after `if`.
    pub fn parse(s: &str) -> Result<Cond, String> {
        let toks = cond_tokens(s)?;
        if toks.is_empty() {
            return Err("`if` needs a condition".into());
        }
        let mut p = CondParser { toks, i: 0 };
        let c = p.any()?;
        if p.i < p.toks.len() {
            return Err(format!("\"{}\" is not understood in \"{s}\"", p.toks[p.i]));
        }
        Ok(c)
    }
}

fn cond_tokens(s: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' || c == ')' {
            out.push(c.to_string());
            i += 1;
        } else if (c == '&' || c == '|') && cs.get(i + 1) == Some(&c) {
            out.push(if c == '&' { "and".into() } else { "or".into() });
            i += 2;
        } else if "=!<>".contains(c) {
            let two: String = cs[i..(i + 2).min(cs.len())].iter().collect();
            if ["==", "!=", ">=", "<="].contains(&two.as_str()) {
                out.push(two);
                i += 2;
            } else if c == '!' {
                out.push("not".into());
                i += 1;
            } else {
                out.push(if c == '=' { "==".into() } else { c.to_string() });
                i += 1;
            }
        } else if c.is_alphanumeric() || c == '_' || c == '-' || c == '.' {
            let start = i;
            while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_' || cs[i] == '-' || cs[i] == '.') {
                i += 1;
            }
            out.push(cs[start..i].iter().collect::<String>().to_lowercase());
        } else {
            return Err(format!("\"{c}\" cannot be in a condition"));
        }
    }
    Ok(out)
}

struct CondParser {
    toks: Vec<String>,
    i: usize,
}

impl CondParser {
    fn peek(&self) -> Option<&str> {
        self.toks.get(self.i).map(String::as_str)
    }

    fn next(&mut self) -> Option<String> {
        let t = self.toks.get(self.i).cloned();
        self.i += 1;
        t
    }

    fn any(&mut self) -> Result<Cond, String> {
        let mut v = vec![self.all()?];
        while matches!(self.peek(), Some("or" | "||")) {
            self.i += 1;
            v.push(self.all()?);
        }
        Ok(if v.len() == 1 { v.remove(0) } else { Cond::Any(v) })
    }

    fn all(&mut self) -> Result<Cond, String> {
        let mut v = vec![self.not()?];
        while matches!(self.peek(), Some("and" | "&&")) {
            self.i += 1;
            v.push(self.not()?);
        }
        Ok(if v.len() == 1 { v.remove(0) } else { Cond::All(v) })
    }

    fn not(&mut self) -> Result<Cond, String> {
        if self.peek() == Some("not") {
            self.i += 1;
            return Ok(Cond::Not(Box::new(self.not()?)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Cond, String> {
        let Some(t) = self.next() else { return Err("the condition ends too soon".into()) };
        match t.as_str() {
            "(" => {
                let c = self.any()?;
                if self.next().as_deref() != Some(")") {
                    return Err("a \"(\" is not closed".into());
                }
                Ok(c)
            }
            "true" | "always" => Ok(Cond::Const(true)),
            "false" | "never" => Ok(Cond::Const(false)),
            "art" => match self.next() {
                Some(slot) if crate::theme::user::SLOTS.contains(&slot.as_str()) => Ok(Cond::Art(slot)),
                Some(slot) => Err(format!("art {slot}: the slots are {}", crate::theme::user::SLOTS.join(", "))),
                None => Err("art needs a slot: art mascot".into()),
            },
            var => {
                if !VARS.iter().any(|(v, _)| *v == var) {
                    let names: Vec<&str> = VARS.iter().map(|(v, _)| *v).collect();
                    let hint = crate::theme::user::nearest(var, &names).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
                    return Err(format!("\"{var}\" is not something a condition knows{hint}: {}, art <slot>", names.join(", ")));
                }
                let op = match self.peek() {
                    Some("==") => Op::Eq,
                    Some("!=") => Op::Ne,
                    Some(">=") => Op::Ge,
                    Some("<=") => Op::Le,
                    Some(">") => Op::Gt,
                    Some("<") => Op::Lt,
                    _ if var == "tab" => return Err("tab needs a comparison: tab == diagrams".into()),
                    _ => return Ok(Cond::Some(var.to_string())),
                };
                self.i += 1;
                let Some(v) = self.next() else { return Err(format!("{var} is compared with nothing")) };
                let val = match v.parse::<i64>() {
                    Ok(n) => Val::Num(n),
                    Err(_) => Val::Word(v.clone()),
                };
                match (&val, var) {
                    (Val::Word(w), "tab") if !crate::theme::TAB_IDS.contains(&w.as_str()) => Err(format!("\"{w}\" is not a tab: {}", crate::theme::TAB_IDS.join(", "))),
                    (Val::Num(_), "tab") => Err("tab is a name: tab == diagrams".into()),
                    (Val::Word(w), _) if var != "tab" => Err(format!("{var} is a number, not \"{w}\"")),
                    _ => Ok(Cond::Cmp(var.to_string(), op, val)),
                }
            }
        }
    }
}

/// One piece of a layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub kind: String,
    /// `text "…"`'s text, `art <slot>`'s slot.
    pub arg: Option<String>,
    pub size: Option<Size>,
    pub when: Option<Cond>,
    /// The size when `when` does not hold; None: hidden.
    pub other: Option<Size>,
    /// Options in the order given (a later one wins).
    pub opts: Vec<(String, String)>,
    pub children: Vec<Node>,
    /// Where it is in its file (for messages).
    pub line: usize,
}

impl Node {
    pub fn new(kind: &str) -> Node {
        Node { kind: kind.into(), arg: None, size: None, when: None, other: None, opts: vec![], children: vec![], line: 0 }
    }

    /// An option's value; the last one given wins.
    pub fn opt(&self, key: &str) -> Option<&str> {
        self.opts.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// A yes/no option.
    pub fn flag(&self, key: &str) -> Option<bool> {
        self.opt(key).and_then(parse_bool)
    }

    pub fn num(&self, key: &str) -> Option<u16> {
        self.opt(key).and_then(|v| v.trim().parse().ok())
    }

    /// The size it takes in `c`; None: hidden.
    pub fn size_in(&self, c: &Ctx, default: Size) -> Option<Size> {
        if self.flag("hidden") == Some(true) {
            return None;
        }
        match &self.when {
            Some(w) if !w.eval(c) => self.other,
            _ => Some(self.size.unwrap_or(default)),
        }
    }

    /// The id the theme's `[panels.<id>]` uses: its `id`, else its kind.
    pub fn id(&self) -> &str {
        self.opt("id").unwrap_or(&self.kind)
    }

    /// Sets an option the way a theme's `[panels]` does: `size`, `if`,
    /// `else` and `hidden` change how it is placed; the rest are options.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let key = key.trim().to_ascii_lowercase().replace('-', "_");
        match key.as_str() {
            "size" => self.size = Some(Size::parse(value).ok_or_else(|| format!("size \"{value}\" is not a size (12, 8+, 30%, *, 2*, auto)"))?),
            "if" => self.when = Some(Cond::parse(value)?),
            "else" => self.other = Some(Size::parse(value).ok_or_else(|| format!("else \"{value}\" is not a size"))?),
            _ => self.opts.push((key, value.to_string())),
        }
        Ok(())
    }

    /// Every node, depth first.
    pub fn walk(&self, f: &mut dyn FnMut(&Node)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Node)) {
        f(self);
        for c in self.children.iter_mut() {
            c.walk_mut(f);
        }
    }
}

pub fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" | "none" => Some(false),
        _ => None,
    }
}

/// A line's words; quotes keep spaces in, and a word that starts with a
/// quote is the piece's argument.
fn words(s: &str, line: usize) -> Result<Vec<(String, bool)>, String> {
    let mut out = vec![];
    let mut cur = String::new();
    let (mut quoted, mut started_quoted, mut any) = (false, false, false);
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '\\' if quoted => {
                if let Some(n) = cs.next() {
                    cur.push(match n {
                        'n' => '\n',
                        n => n,
                    });
                }
            }
            '"' => {
                if !any {
                    started_quoted = true;
                }
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push((std::mem::take(&mut cur), started_quoted));
                }
                (started_quoted, any) = (false, false);
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err(format!("line {line}: a quote is not closed"));
    }
    if any {
        out.push((cur, started_quoted));
    }
    Ok(out)
}

/// `key=value`, not a comparison (`width>=3`, `tab==code`).
fn is_option(w: &str) -> bool {
    match w.find('=') {
        Some(i) if i > 0 => {
            let before = w[..i].chars().last().unwrap_or(' ');
            let after = w[i + 1..].chars().next().unwrap_or(' ');
            !"!<>=".contains(before) && after != '=' && w[..i].chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
        }
        _ => false,
    }
}

/// The line without its comment (`#` outside quotes).
fn uncomment(s: &str) -> &str {
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &s[..i],
            _ => {}
        }
    }
    s
}

fn parse_line(text: &str, line: usize) -> Result<Node, String> {
    let ws = words(text, line)?;
    let at = |e: String| format!("line {line}: {e}");
    let mut it = ws.into_iter();
    let Some((kind, q)) = it.next() else { return Err(at("empty".into())) };
    if q {
        return Err(at(format!("a line starts with a piece's name, not \"{kind}\"")));
    }
    let mut n = Node::new(&kind.to_ascii_lowercase());
    n.line = line;
    let rest: Vec<(String, bool)> = it.collect();
    let mut i = 0;
    while i < rest.len() {
        let (w, quoted) = &rest[i];
        i += 1;
        if *quoted {
            if n.arg.is_some() {
                return Err(at(format!("{} takes one text", n.kind)));
            }
            n.arg = Some(w.clone());
        } else if w == "if" {
            // The condition runs to `else` or to an option (`key=value`).
            let mut cond = vec![];
            while i < rest.len() && !(rest[i].0 == "else" && !rest[i].1) && !is_option(&rest[i].0) {
                cond.push(rest[i].0.clone());
                i += 1;
            }
            n.when = Some(Cond::parse(&cond.join(" ")).map_err(at)?);
            if rest.get(i).is_some_and(|(w, q)| w == "else" && !q) {
                i += 1;
                let Some((s, _)) = rest.get(i) else { return Err(at("else needs a size".into())) };
                n.other = Some(Size::parse(s).ok_or_else(|| at(format!("else \"{s}\" is not a size")))?);
                i += 1;
            }
        } else if let Some((k, v)) = w.split_once('=') {
            if k.is_empty() {
                return Err(at(format!("\"{w}\" has no name before =")));
            }
            n.set(k, v).map_err(at)?;
        } else if let Some(s) = Size::parse(w) {
            if n.size.is_some() {
                return Err(at(format!("two sizes ({w} is the second)")));
            }
            n.size = Some(s);
        } else if n.kind == "art" && n.arg.is_none() {
            n.arg = Some(w.clone());
        } else {
            n.opts.push((w.to_ascii_lowercase().replace('-', "_"), "true".into()));
        }
    }
    Ok(n)
}

/// A layout file's tree. More than one top line: they go in a column.
pub fn parse(src: &str) -> Result<Node, String> {
    let mut items: Vec<(usize, Node)> = vec![];
    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        let text = uncomment(raw);
        if text.trim().is_empty() {
            continue;
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        if lead.contains('\t') {
            return Err(format!("line {line}: indent with spaces, not tabs"));
        }
        items.push((lead.len(), parse_line(text.trim(), line)?));
    }
    if items.is_empty() {
        return Err("the layout is empty".into());
    }
    let base = items[0].0;
    if let Some((_, n)) = items.iter().find(|(d, _)| *d < base) {
        return Err(format!("line {}: indented less than the first line", n.line));
    }
    let mut i = 0;
    let mut roots = build(&mut items, &mut i, base)?;
    Ok(if roots.len() == 1 {
        roots.remove(0)
    } else {
        let mut c = Node::new("column");
        c.children = roots;
        c
    })
}

fn build(items: &mut [(usize, Node)], i: &mut usize, depth: usize) -> Result<Vec<Node>, String> {
    let mut out: Vec<Node> = vec![];
    while *i < items.len() {
        let d = items[*i].0;
        if d < depth {
            break;
        }
        if d > depth {
            let Some(parent) = out.last_mut() else { return Err(format!("line {}: indented more than the line above needs", items[*i].1.line)) };
            parent.children = build(items, i, d)?;
            continue;
        }
        out.push(std::mem::replace(&mut items[*i].1, Node::new("")));
        *i += 1;
        if let Some((next, n)) = items.get(*i)
            && *next < depth
            && let Some(prev_depth) = items[..*i].iter().rev().map(|(d, _)| *d).find(|d| *d < depth)
            && *next > prev_depth
        {
            return Err(format!("line {}: its indent matches no line above it", n.line));
        }
    }
    Ok(out)
}

/// Mistakes that do not stop the layout from drawing: unknown pieces and
/// options, containers without pieces, pieces with pieces in them.
pub fn check(root: &Node) -> Vec<String> {
    let mut out = vec![];
    root.walk(&mut |n| {
        let at = format!("line {}: {}", n.line, n.kind);
        let is_container = CONTAINERS.contains(&n.kind.as_str());
        if !is_container && pieces::find(&n.kind).is_none() {
            let names: Vec<&str> = CONTAINERS.iter().copied().chain(pieces::PIECES.iter().map(|p| p.name)).collect();
            let hint = crate::theme::user::nearest(&n.kind, &names).map(|x| format!(" (did you mean {x}?)")).unwrap_or_default();
            out.push(format!("line {}: \"{}\" is not a piece{hint}; `cosmo-nerd-tui layout pieces` lists them", n.line, n.kind));
            return;
        }
        if is_container && n.children.is_empty() {
            out.push(format!("{at} has nothing in it"));
        }
        if !is_container && !n.children.is_empty() {
            out.push(format!("{at} cannot hold other pieces"));
        }
        if n.kind == "line" {
            for c in &n.children {
                if pieces::find(&c.kind).is_some_and(|p| !p.inline) || CONTAINERS.contains(&c.kind.as_str()) {
                    out.push(format!("line {}: {} cannot sit in a line (text, tabs, stats … can)", c.line, c.kind));
                }
            }
        }
        out.extend(pieces::check_opts(n).into_iter().map(|e| format!("{at}: {e}")));
    });
    out
}

/// A layout ready to draw: its tree with the theme's `[panels]` applied.
#[derive(Clone, Debug)]
pub struct Layout {
    pub name: String,
    pub root: Node,
    /// The file it was read from (None: built in, or in the theme's file).
    pub file: Option<PathBuf>,
    pub warnings: Vec<String>,
}

/// The folder for your layouts.
pub fn layouts_dir() -> PathBuf {
    paths::config_dir().join("layouts")
}

/// Your layout file `name`, if there is one.
pub fn user_file(name: &str) -> Option<PathBuf> {
    let p = layouts_dir().join(format!("{name}.layout"));
    p.is_file().then_some(p)
}

/// Every layout: built-in ones, then yours (name, yours).
pub fn available() -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = BUILTIN.iter().map(|(n, _)| (n.to_string(), false)).collect();
    if let Ok(rd) = std::fs::read_dir(layouts_dir()) {
        let mut mine: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".layout").map(str::to_string)).collect();
        mine.sort();
        for n in mine {
            out.retain(|(o, _)| *o != n);
            out.push((n, true));
        }
    }
    out
}

/// The text of layout `name` (yours, else built in): `layout show`.
pub fn source_text(name: &str) -> Result<String> {
    if let Some(p) = user_file(name) {
        return std::fs::read_to_string(&p).map_err(|e| anyhow!("{}: {e}", p.display()));
    }
    BUILTIN.iter().find(|(n, _)| *n == name).map(|(_, s)| s.to_string()).ok_or_else(|| anyhow!("no layout named \"{name}\": {}", available().into_iter().map(|a| a.0).collect::<Vec<_>>().join(", ")))
}

/// A layout of your own, `name`, copied from `from`: `layout new`.
pub fn scaffold(name: &str, from: &str) -> Result<PathBuf> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(anyhow!("\"{name}\": a layout's name is letters, digits, - and _"));
    }
    let file = layouts_dir().join(format!("{name}.layout"));
    if file.exists() {
        return Err(anyhow!("{} is there already", crate::theme::user::pretty(&file)));
    }
    let text = source_text(from)?;
    let first = text.lines().position(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty()).unwrap_or(0);
    let body: Vec<&str> = text.lines().skip(first).collect();
    let head = format!("# {name}: your layout, from {from}.\n#\n# One piece per line, indented under the one it sits in. After the name:\n# a size (12, 8+, 30%, *, 2*, auto), options (key=value, or a word for\n# \"on\"), and `if …` to show it only sometimes (`else` gives another size).\n# Every piece and option: `cosmo-nerd-tui layout pieces`.\n\n");
    std::fs::create_dir_all(layouts_dir())?;
    std::fs::write(&file, head + &body.join("\n") + "\n")?;
    Ok(file)
}

/// The source of layout `name`: the theme's own when it names that, else
/// yours, else a built-in one.
pub fn source(name: &str, t: &Theme) -> Result<(String, Option<PathBuf>)> {
    if name == t.layout
        && let Some((text, file)) = &t.layout_src
    {
        return Ok((text.clone(), file.clone()));
    }
    if let Some(p) = user_file(name) {
        let text = std::fs::read_to_string(&p).map_err(|e| anyhow!("{}: {e}", p.display()))?;
        return Ok((text, Some(p)));
    }
    BUILTIN
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| (s.to_string(), None))
        .ok_or_else(|| anyhow!("no layout named \"{name}\" (built-in: {}; yours go in {})", BUILTIN.iter().map(|b| b.0).collect::<Vec<_>>().join(", "), crate::theme::user::pretty(&layouts_dir())))
}

impl Layout {
    /// Layout `name` for theme `t`.
    pub fn load(name: &str, t: &Theme) -> Result<Layout> {
        let (text, file) = source(name, t)?;
        let where_ = file.as_ref().map(|p| crate::theme::user::pretty(p)).unwrap_or_else(|| if name == t.layout && t.layout_src.is_some() { format!("theme {}", t.id) } else { "built-in".into() });
        let root = parse(&text).map_err(|e| anyhow!("layout {name} ({where_}): {e}"))?;
        Ok(Layout::from_tree(name, root, file, t))
    }

    /// A tree with the theme's `[panels]` applied: by kind first, then by id.
    pub fn from_tree(name: &str, mut root: Node, file: Option<PathBuf>, t: &Theme) -> Layout {
        let mut warnings: Vec<String> = check(&root).into_iter().map(|w| format!("layout {name}: {w}")).collect();
        let mut used = std::collections::HashSet::new();
        let mut apply = |n: &mut Node, warnings: &mut Vec<String>| {
            let mut keys = vec![n.kind.clone()];
            if let Some(id) = n.opt("id").filter(|id| *id != n.kind) {
                keys.push(id.to_string());
            }
            for k in keys {
                if let Some(opts) = t.panels.get(&k) {
                    used.insert(k.clone());
                    for (key, v) in opts {
                        let r = pieces::check_opt(&n.kind, key, v).and_then(|_| n.set(key, v));
                        if let Err(e) = r {
                            warnings.push(format!("theme {}: panels.{k}.{key}: {e}", t.id));
                        }
                    }
                }
            }
        };
        root.walk_mut(&mut |n| apply(n, &mut warnings));
        // `main` shows the tab's own piece: give it one of each, with
        // main's options, then the theme's for that kind.
        root.walk_mut(&mut |n| {
            if n.kind == "main" && n.children.is_empty() {
                n.children = ["terminal", "editor", "diagram", "screens", "project"]
                    .iter()
                    .map(|k| {
                        let mut c = Node::new(k);
                        c.line = n.line;
                        c.opts = n.opts.iter().filter(|(k, _)| k != "id" && k != "hidden").cloned().collect();
                        apply(&mut c, &mut warnings);
                        c
                    })
                    .collect();
            }
        });
        let ids = {
            let mut v = vec![];
            root.walk(&mut |n| {
                v.push(n.kind.clone());
                if let Some(id) = n.opt("id") {
                    v.push(id.to_string());
                }
            });
            v
        };
        // Only against the theme's own layout: its ids may be in no other.
        let mut unknown: Vec<&String> = t.panels.keys().filter(|k| name == t.layout && !ids.contains(k) && pieces::find(k).is_none() && !CONTAINERS.contains(&k.as_str())).collect();
        unknown.sort();
        for k in unknown {
            let names: Vec<&str> = ids.iter().map(String::as_str).collect();
            let hint = crate::theme::user::nearest(k, &names).map(|x| format!(" (did you mean {x}?)")).unwrap_or_default();
            warnings.push(format!("theme {}: [panels.{k}]: layout {name} has no piece or id \"{k}\"{hint}", t.id));
        }
        Layout { name: name.to_string(), root, file, warnings }
    }

    /// The layout drawn before any loaded (and when nothing can be).
    pub fn fallback() -> Layout {
        let root = parse(BUILTIN[0].1).expect("the built-in layouts parse");
        Layout { name: BUILTIN[0].0.to_string(), root, file: None, warnings: vec![] }
    }

    /// Every id a layout gives its pieces.
    pub fn ids(&self) -> Vec<String> {
        let mut v = vec![];
        self.root.walk(&mut |n| {
            if let Some(id) = n.opt("id") {
                v.push(id.to_string());
            }
        });
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_parses_with_sizes_options_and_conditions() {
        let src = r#"
# a comment
column
  line 1 bg=surface
    text "a # not a comment" color=accent bold
    tabs align=end room=20
  row                         # the body
    column 38 if width >= 110 else 32 id=side
      mascot 13 if height >= 34 and art mascot
      sessions 8+
    main
  status 1 style=vim
"#;
        let root = parse(src).unwrap();
        assert_eq!(root.kind, "column");
        assert_eq!(root.children.len(), 3);
        let line = &root.children[0];
        assert_eq!(line.size, Some(Size::Len(1)));
        assert_eq!(line.children[0].arg.as_deref(), Some("a # not a comment"));
        assert_eq!(line.children[0].flag("bold"), Some(true));
        assert_eq!(line.children[1].num("room"), Some(20));
        let side = &root.children[1].children[0];
        assert_eq!((side.size, side.other, side.id()), (Some(Size::Len(38)), Some(Size::Len(32)), "side"));
        assert!(matches!(side.when, Some(Cond::Cmp(ref v, Op::Ge, Val::Num(110))) if v == "width"));
        assert!(matches!(&side.children[0].when, Some(Cond::All(v)) if v.len() == 2));
        assert_eq!(side.children[1].size, Some(Size::Min(8)));
        assert_eq!(root.children[2].opt("style"), Some("vim"));
        assert!(check(&root).is_empty(), "{:?}", check(&root));
    }

    #[test]
    fn mistakes_say_where_and_what() {
        let e = |s: &str| parse(s).unwrap_err();
        assert!(e("column\n  row 1 2\n").contains("line 2: two sizes"), "{}", e("column\n  row 1 2\n"));
        assert!(e("column\n\trow\n").contains("spaces"));
        assert!(e("column\n  text \"open\n").contains("quote"));
        assert!(e("column\n  row if widht > 3\n").contains("did you mean width"));
        assert!(e("column\n  row if tab == settings\n").contains("not a tab"));
        assert!(e("column\n    row\n  row\n").contains("line 3"), "{}", e("column\n    row\n  row\n"));
        let root = parse("column\n  sesions\n  status stlye=vim\n  line\n    sessions\n").unwrap();
        let w = check(&root);
        assert!(w.iter().any(|w| w.contains("did you mean sessions")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("did you mean style")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("cannot sit in a line")), "{w:?}");
    }

    #[test]
    fn every_builtin_layout_is_clean() {
        let t = Theme::builtin("orbit").unwrap();
        for (name, _) in BUILTIN {
            let l = Layout::load(name, &t).unwrap();
            assert!(l.warnings.is_empty(), "{name}: {:?}", l.warnings);
        }
    }

    #[test]
    fn conditions_read_the_screen_and_the_model() {
        let t = Theme::builtin("orbit").unwrap();
        let m = Model::demo(Tab::Diagrams, 0.);
        let c = Ctx { t: &t, m: &m, w: 120, h: 30, cols: 140, rows: 42 };
        let yes = |s: &str| Cond::parse(s).unwrap().eval(&c);
        assert!(yes("width >= 120 and tab == diagrams"));
        assert!(!yes("tab != diagrams or height > 30"));
        assert!(yes("not (cols < 100) && radar"));
        assert!(yes("art mascot"));
        assert!(yes("sessions == 5"));
    }
}
