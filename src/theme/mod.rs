//! Themes: a TOML file with a palette, a style (borders, icons, spinner,
//! layout), glyph overrides and art for named slots. A theme can inherit
//! another and change only what it wants. The built-in ones live in
//! `themes/` of this repository; users add their own under
//! `<config>/themes/<id>/theme.toml` (or `<config>/themes/<id>.toml`), with
//! their pictures next to it. See `docs/themes.md`.

pub mod art;
pub mod color;
pub mod font;
pub mod text;
pub mod user;

use crate::paths;
use anyhow::{Context, Result, anyhow};
use art::{Anchor, Art, Fit, Sprite, TextArt};
use color::{Paint, Rgb};
use ratatui::symbols::border;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The built-in themes: (id, TOML source).
pub const BUILTIN: &[(&str, &str)] = &[
    ("orbit", include_str!("../../themes/orbit.toml")),
    ("kosmos", include_str!("../../themes/kosmos.toml")),
    ("arcade", include_str!("../../themes/arcade.toml")),
    ("phosphor", include_str!("../../themes/phosphor.toml")),
];

/// The theme every other starts from.
pub const BASE: &str = "orbit";

/// Palette entries every theme has (a theme may add more, for its art).
pub const COLORS: &[&str] = &[
    "bg", "surface", "raised", "fg", "dim", "faint", "accent", "accent2", "ok", "warn", "err", "info", "border", "border_focus", "selection",
];

/// The layouts a theme can pick (`[style] layout`).
pub const LAYOUTS: &[&str] = &["orbit", "cockpit", "arcade", "zen"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Icons {
    /// Nerd Font glyphs (a patched font is needed).
    #[default]
    Nerd,
    /// Plain Unicode symbols any font has.
    Unicode,
    /// Only ASCII.
    Ascii,
}

impl Icons {
    fn parse(s: &str) -> Option<Icons> {
        match s.trim().to_ascii_lowercase().as_str() {
            "nerd" | "nerdfont" | "nerd-font" => Some(Icons::Nerd),
            "unicode" => Some(Icons::Unicode),
            "ascii" => Some(Icons::Ascii),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Border {
    Plain,
    #[default]
    Rounded,
    Double,
    Thick,
    Ascii,
    /// Quadrant blocks: a chunky pixel frame.
    Pixel,
    /// Thin block lines (one-eighth blocks).
    Block,
    None,
}

impl Border {
    pub fn parse(s: &str) -> Option<Border> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "plain" | "single" => Border::Plain,
            "rounded" | "round" => Border::Rounded,
            "double" => Border::Double,
            "thick" | "heavy" => Border::Thick,
            "ascii" => Border::Ascii,
            "pixel" | "quadrant" => Border::Pixel,
            "block" | "eighth" => Border::Block,
            "none" | "hidden" => Border::None,
            _ => return None,
        })
    }

    pub fn set(self) -> border::Set<'static> {
        match self {
            Border::Plain => border::PLAIN,
            Border::Rounded => border::ROUNDED,
            Border::Double => border::DOUBLE,
            Border::Thick => border::THICK,
            Border::Ascii => border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            },
            Border::Pixel => border::QUADRANT_OUTSIDE,
            Border::Block => border::ONE_EIGHTH_WIDE,
            Border::None => border::EMPTY,
        }
    }

    pub fn visible(self) -> bool {
        self != Border::None
    }
}

/// The tabs (Sessions, Code, Diagrams, Screens) by id, in their usual order.
pub const TAB_IDS: &[&str] = &["sessions", "code", "diagrams", "screens", "project"];

/// Where the tab bar goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabPos {
    /// Where the layout puts it.
    #[default]
    Layout,
    Top,
    Bottom,
    /// A column of tabs, like an activity bar.
    Left,
    Right,
    /// No tab bar; keys and commands still switch tabs.
    Hidden,
}

/// Where the tabs sit along their bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAlign {
    Start,
    Center,
    End,
}

/// How the tab in use stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabLook {
    /// Filled with the accent colour.
    #[default]
    Block,
    /// Accent text, underlined (a bar beside it in a column).
    Underline,
    /// `[Code]`.
    Brackets,
}

/// The `[tabs]` of a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Tabs {
    pub position: TabPos,
    /// None: centred on a row, from the top in a column.
    pub align: Option<TabAlign>,
    pub look: TabLook,
    /// None: as the layout likes.
    pub icons: Option<bool>,
    pub numbers: Option<bool>,
    /// Tab ids in the order they show; 1–4 and Tab follow it. A tab left
    /// out is not on the bar (commands still open it).
    pub order: Vec<String>,
    /// Other names for tabs, by id.
    pub labels: HashMap<String, String>,
}

impl Default for Tabs {
    fn default() -> Self {
        Tabs { position: TabPos::Layout, align: None, look: TabLook::Block, icons: None, numbers: None, order: TAB_IDS.iter().map(|s| s.to_string()).collect(), labels: HashMap::new() }
    }
}

/// What a layout piece changes while it and what is in it are drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Over {
    pub colors: Vec<(String, Rgb)>,
    pub border: Option<Border>,
    pub upper: Option<bool>,
}

/// A resolved theme, ready to draw with.
#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    /// The layout it is made for: a built-in one, yours, or its own.
    pub layout: String,
    /// The theme's own layout (`[layout] tree`, or a `.layout` file next to
    /// it): its text and file.
    pub layout_src: Option<(String, Option<PathBuf>)>,
    /// `[panels.<piece or id>]`: options for layout pieces, in order.
    pub panels: HashMap<String, Vec<(String, String)>>,
    /// `[text]`: words in place of the defaults ([`text::TEXTS`]).
    texts: HashMap<String, String>,
    /// What the piece being drawn changes (colours, border, titles).
    over: RefCell<Vec<Over>>,
    colors: HashMap<String, Rgb>,
    pub border: Border,
    pub icons: Icons,
    glyphs: HashMap<String, String>,
    pub spinner: Vec<String>,
    pub spinner_fps: f32,
    /// Filled and empty part of meters.
    pub bar: (String, String),
    pub upper_titles: bool,
    /// Where the tabs go and how they look.
    pub tabs: Tabs,
    /// Text drawn with the block font in the banner slot when the theme
    /// has no banner art.
    pub banner: Option<String>,
    art: HashMap<String, Art>,
    /// The 16 terminal colours agents print with (black, red, green,
    /// yellow, blue, magenta, cyan, white, then the bright ones). Made from
    /// the palette unless the theme's `[ansi]` names them.
    pub ansi: [Rgb; 16],
    /// Where a user theme's file is (relative art paths start here).
    pub file: Option<PathBuf>,
    /// Every file it was read from (its own, its parents', its pictures):
    /// when one changes, the theme is read again.
    pub sources: Vec<PathBuf>,
    /// What could not be read; the rest of the theme still works.
    pub warnings: Vec<String>,
}

impl Theme {
    /// A palette colour; an unknown name gives the foreground.
    pub fn c(&self, name: &str) -> Rgb {
        self.try_c(name).or_else(|| self.try_c("fg")).unwrap_or(Rgb(220, 220, 220))
    }

    pub fn try_c(&self, name: &str) -> Option<Rgb> {
        let over = self.over.borrow();
        for o in over.iter().rev() {
            if let Some((_, c)) = o.colors.iter().rev().find(|(n, _)| n == name) {
                return Some(*c);
            }
        }
        self.colors.get(name).copied()
    }

    /// A colour as written in a file: a palette name or `#rrggbb`.
    pub fn paint(&self, s: &str) -> Option<Rgb> {
        Paint::parse(s).resolve(|n| self.try_c(n))
    }

    /// The border the piece being drawn uses.
    pub fn border(&self) -> Border {
        self.over.borrow().iter().rev().find_map(|o| o.border).unwrap_or(self.border)
    }

    /// While a piece is drawn: its colours, border, titles.
    pub fn push_over(&self, o: Over) {
        self.over.borrow_mut().push(o);
    }

    pub fn pop_over(&self) {
        self.over.borrow_mut().pop();
    }

    /// A text by key ([`text::TEXTS`]): the theme's, else the default.
    pub fn text(&self, key: &str) -> String {
        self.texts.get(key).cloned().or_else(|| text::default(key).map(str::to_string)).unwrap_or_else(|| key.to_string())
    }

    /// A text with a number in it: `key_one` when it is 1.
    pub fn text_n(&self, key: &str, n: usize, var: &dyn Fn(&str) -> Option<String>) -> String {
        let one = format!("{key}_one");
        let k = if n == 1 && (self.texts.contains_key(&one) || text::default(&one).is_some()) { one } else { key.to_string() };
        self.text_with(&k, var)
    }

    /// A text with its `{placeholders}` filled in (left as written when
    /// one has no value).
    pub fn text_with(&self, key: &str, var: &dyn Fn(&str) -> Option<String>) -> String {
        let s = self.text(key);
        text::fill_in(&s, var).unwrap_or(s)
    }

    /// The texts this theme changes.
    pub fn texts(&self) -> &HashMap<String, String> {
        &self.texts
    }

    pub fn color_names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.colors.keys().map(String::as_str).collect();
        v.sort();
        v
    }

    /// A glyph by name ([`glyph_names`]): the theme's own, else the icon set's.
    pub fn glyph(&self, name: &str) -> &str {
        self.glyphs.get(name).map(String::as_str).unwrap_or_else(|| default_glyph(self.icons, name))
    }

    /// No art (`art = false`): the layouts' art pieces stay empty.
    pub fn drop_art(&mut self) {
        self.art.clear();
    }

    pub fn art(&self, slot: &str) -> Option<&Art> {
        self.art.get(slot)
    }

    pub fn art_slots(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.art.keys().map(String::as_str).collect();
        v.sort();
        v
    }

    /// The spinner frame at `secs`.
    pub fn spin(&self, secs: f64) -> &str {
        if self.spinner.is_empty() {
            return "";
        }
        let i = (secs * self.spinner_fps.max(0.1) as f64) as usize % self.spinner.len();
        &self.spinner[i]
    }

    /// A meter `width` cells wide, `frac` full.
    pub fn meter(&self, frac: f32, width: usize) -> (String, String) {
        let full = ((frac.clamp(0., 1.) * width as f32).round() as usize).min(width);
        (self.bar.0.repeat(full), self.bar.1.repeat(width - full))
    }

    pub fn title(&self, s: &str) -> String {
        let upper = self.over.borrow().iter().rev().find_map(|o| o.upper).unwrap_or(self.upper_titles);
        if upper { s.to_uppercase() } else { s.to_string() }
    }

    /// The built-in theme `id`.
    pub fn builtin(id: &str) -> Result<Theme> {
        load(id, &mut Vec::new())
    }

    /// `id`: a user theme if there is one, else a built-in one. Its
    /// warnings include its layout's and its `[panels]`'.
    pub fn load(id: &str) -> Result<Theme> {
        let mut t = load(id, &mut Vec::new())?;
        match crate::ui::tree::Layout::load(&t.layout, &t) {
            Ok(l) => t.warnings.extend(l.warnings),
            Err(e) => t.warnings.push(format!("{id}: {e:#}")),
        }
        Ok(t)
    }
}

/// Every theme there is: built-in ones, then the user's (id, from user dir).
pub fn available() -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = BUILTIN.iter().map(|(id, _)| (id.to_string(), false)).collect();
    if let Ok(rd) = std::fs::read_dir(paths::themes_dir()) {
        let mut user: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_name()?.to_string_lossy().to_string();
                if p.is_dir() && p.join("theme.toml").is_file() {
                    Some(name)
                } else {
                    name.strip_suffix(".toml").map(str::to_string)
                }
            })
            .collect();
        user.sort();
        for id in user {
            out.retain(|(o, _)| *o != id);
            out.push((id, true));
        }
    }
    out
}

/// The file of user theme `id`, if there is one.
pub fn user_file(id: &str) -> Option<PathBuf> {
    let dir = paths::themes_dir();
    [dir.join(id).join("theme.toml"), dir.join(format!("{id}.toml"))].into_iter().find(|p| p.is_file())
}

// ---- the file ----------------------------------------------------------------

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct ThemeFile {
    meta: MetaIn,
    palette: HashMap<String, String>,
    style: StyleIn,
    glyphs: HashMap<String, String>,
    art: HashMap<String, ArtIn>,
    ansi: HashMap<String, String>,
    tabs: TabsIn,
    layout: LayoutIn,
    panels: HashMap<String, toml::Table>,
    text: toml::Table,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct LayoutIn {
    /// The theme's own layout, written in the file.
    tree: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct TabsIn {
    position: Option<String>,
    align: Option<String>,
    style: Option<String>,
    icons: Option<bool>,
    numbers: Option<bool>,
    order: Option<Vec<String>>,
    labels: HashMap<String, String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct MetaIn {
    name: Option<String>,
    author: Option<String>,
    description: Option<String>,
    inherits: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct StyleIn {
    layout: Option<String>,
    border: Option<String>,
    icons: Option<String>,
    spinner: Option<SpinnerIn>,
    spinner_fps: Option<f32>,
    bar: Option<[String; 2]>,
    titles: Option<String>,
    banner: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum SpinnerIn {
    Named(String),
    Frames(Vec<String>),
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct ArtIn {
    /// One pixel map.
    pixels: Option<String>,
    /// Several pixel maps: an animation.
    frames: Option<Vec<String>>,
    legend: HashMap<String, String>,
    /// A picture file (PNG, JPEG, GIF; a GIF animates), relative to the theme.
    image: Option<String>,
    /// Text art, inline (frames split by `---` lines).
    text: Option<String>,
    /// Text art from a file.
    text_file: Option<String>,
    /// Text art colour.
    color: Option<String>,
    fps: Option<f32>,
    fit: Option<String>,
    anchor: Option<String>,
    /// `false` removes the slot's art inherited from the parent.
    enabled: Option<bool>,
}

pub fn spinner_named(name: &str) -> Option<Vec<&'static str>> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "orbit" => vec!["◜", "◝", "◞", "◟"],
        "braille" => vec!["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"],
        "dots" => vec!["·  ", "·· ", "···", " ··", "  ·", "   "],
        "line" => vec!["-", "\\", "|", "/"],
        "blocks" => vec!["▖", "▘", "▝", "▗"],
        "moon" => vec!["◐", "◓", "◑", "◒"],
        "star" => vec!["✶", "✸", "✹", "✺", "✹", "✷"],
        "pacman" => vec!["ᗧ···", " ᗧ··", "  ᗧ·", "   ᗧ"],
        _ => return None,
    })
}

fn source_of(id: &str) -> Result<(String, Option<PathBuf>)> {
    if let Some(p) = user_file(id) {
        let text = std::fs::read_to_string(&p).with_context(|| format!("read {}", p.display()))?;
        return Ok((text, Some(p)));
    }
    BUILTIN
        .iter()
        .find(|(b, _)| *b == id)
        .map(|(_, src)| (src.to_string(), None))
        .ok_or_else(|| anyhow!("no theme named \"{id}\" (built-in: {}; yours go in {})", BUILTIN.iter().map(|b| b.0).collect::<Vec<_>>().join(", "), paths::themes_dir().display()))
}

/// The files of `id` and its parents, base first.
fn chain(id: &str, seen: &mut Vec<String>) -> Result<Vec<(String, ThemeFile, Option<PathBuf>)>> {
    if seen.iter().any(|s| s == id) {
        return Err(anyhow!("theme \"{id}\" inherits itself"));
    }
    if seen.len() > 8 {
        return Err(anyhow!("themes inherit more than 8 levels deep"));
    }
    seen.push(id.to_string());
    let (text, file) = source_of(id)?;
    let parsed: ThemeFile = toml::from_str(&text).with_context(|| format!("theme \"{id}\" ({})", file.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "built-in".into())))?;
    let parent = match (&parsed.meta.inherits, id) {
        (Some(p), _) => Some(p.clone()),
        (None, BASE) => None,
        // A user theme without `inherits` still starts from the base, so it
        // only needs what it changes.
        (None, _) => Some(BASE.to_string()),
    };
    // A user theme named like a built-in one may inherit that built-in one.
    let mut out = match parent {
        Some(p) if p == id => {
            let src = BUILTIN.iter().find(|(b, _)| *b == id).ok_or_else(|| anyhow!("theme \"{id}\" inherits itself"))?;
            let base: ThemeFile = toml::from_str(src.1)?;
            let mut v = if id == BASE { vec![] } else { chain(BASE, &mut vec![id.to_string()])? };
            v.push((id.to_string(), base, None));
            v
        }
        Some(p) => chain(&p, seen)?,
        None => vec![],
    };
    out.push((id.to_string(), parsed, file));
    Ok(out)
}

fn load(id: &str, seen: &mut Vec<String>) -> Result<Theme> {
    let files = chain(id, seen)?;
    let mut t = Theme {
        id: id.to_string(),
        name: id.to_string(),
        author: String::new(),
        description: String::new(),
        layout: "orbit".into(),
        layout_src: None,
        panels: HashMap::new(),
        texts: HashMap::new(),
        over: RefCell::new(vec![]),
        colors: HashMap::new(),
        border: Border::default(),
        icons: Icons::default(),
        glyphs: HashMap::new(),
        spinner: spinner_named("orbit").unwrap_or_default().into_iter().map(String::from).collect(),
        spinner_fps: 8.,
        bar: ("█".into(), "░".into()),
        upper_titles: false,
        tabs: Tabs::default(),
        banner: None,
        art: HashMap::new(),
        ansi: [Rgb(0, 0, 0); 16],
        file: None,
        sources: vec![],
        warnings: vec![],
    };
    // Art is read last, with the whole chain's palette: a theme that only
    // recolours its parent recolours the parent's pixel art too.
    let mut arts: HashMap<String, Option<(String, ArtIn, Option<PathBuf>)>> = HashMap::new();
    let mut ansi: HashMap<String, (String, String)> = HashMap::new();
    for (fid, f, file) in &files {
        if let Some(p) = file {
            t.sources.push(p.clone());
            if let Ok(text) = std::fs::read_to_string(p) {
                t.warnings.extend(user::lint(fid, &text));
            }
        }
        apply(&mut t, fid, f, file.as_deref());
        for (k, v) in &f.ansi {
            ansi.insert(k.to_ascii_lowercase(), (fid.clone(), v.clone()));
        }
        for (slot, a) in &f.art {
            let keep = a.enabled != Some(false);
            arts.insert(slot.clone(), keep.then(|| (fid.clone(), a.clone(), file.clone())));
        }
    }
    let mut slots: Vec<_> = arts.into_iter().collect();
    slots.sort_by(|a, b| a.0.cmp(&b.0));
    for (slot, spec) in slots {
        let Some((fid, a, file)) = spec else { continue };
        if let Some(dir) = file.as_deref().and_then(Path::parent) {
            for p in a.image.iter().chain(a.text_file.iter()) {
                t.sources.push(dir.join(p));
            }
        }
        match read_art(&t, &a, file.as_deref()) {
            Ok(Some(art)) => {
                t.art.insert(slot, art);
            }
            Ok(None) => {}
            Err(e) => t.warnings.push(format!("{fid}: art.{slot}: {e:#}")),
        }
    }
    for name in COLORS {
        if !t.colors.contains_key(*name) {
            t.warnings.push(format!("palette: no \"{name}\""));
        }
    }
    t.ansi = default_ansi(&t);
    for (k, (fid, v)) in ansi {
        let Some(i) = ANSI.iter().position(|n| *n == k) else {
            t.warnings.push(format!("{fid}: ansi.{k} is not one of {}", ANSI.join(", ")));
            continue;
        };
        match Paint::parse(&v).resolve(|n| t.try_c(n)) {
            Some(c) => t.ansi[i] = c,
            None => t.warnings.push(format!("{fid}: ansi.{k} \"{v}\" is not a colour")),
        }
    }
    Ok(t)
}

/// The names of the 16 terminal colours, in order.
pub const ANSI: [&str; 16] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "bright_black", "bright_red", "bright_green", "bright_yellow", "bright_blue", "bright_magenta", "bright_cyan", "bright_white",
];

/// Terminal colours that sit in the palette: red is `err`, green `ok` and
/// so on; the bright ones a step lighter.
fn default_ansi(t: &Theme) -> [Rgb; 16] {
    let white = Rgb(255, 255, 255);
    let base = [
        t.c("raised"),
        t.c("err"),
        t.c("ok"),
        t.c("warn"),
        t.c("info"),
        t.c("err").mix(t.c("info"), 0.5).mix(white, 0.15),
        t.c("info").mix(t.c("ok"), 0.5),
        t.c("fg").mix(t.c("dim"), 0.3),
    ];
    let mut out = [Rgb(0, 0, 0); 16];
    for i in 0..8 {
        out[i] = base[i];
        out[i + 8] = base[i].mix(white, 0.25);
    }
    out[8] = t.c("faint");
    out[15] = t.c("fg");
    out
}

fn apply(t: &mut Theme, id: &str, f: &ThemeFile, file: Option<&Path>) {
    if let Some(n) = &f.meta.name {
        t.name = n.clone();
    }
    if let Some(a) = &f.meta.author {
        t.author = a.clone();
    }
    if let Some(d) = &f.meta.description {
        t.description = d.clone();
    }
    if file.is_some() {
        t.file = file.map(Path::to_path_buf);
    }
    // Palette: fixed colours first, then names that point at other entries.
    let mut pending: Vec<(String, Paint)> = vec![];
    for (k, v) in &f.palette {
        let k = k.to_ascii_lowercase();
        match Paint::parse(v) {
            Paint::Fixed(c) => {
                t.colors.insert(k, c);
            }
            Paint::Transparent => t.warnings.push(format!("{id}: palette.{k} cannot be transparent")),
            p => pending.push((k, p)),
        }
    }
    for _ in 0..4 {
        pending.retain(|(k, p)| match p.resolve(|n| t.colors.get(n).copied()) {
            Some(c) => {
                t.colors.insert(k.clone(), c);
                false
            }
            None => true,
        });
    }
    for (k, _) in pending {
        t.warnings.push(format!("{id}: palette.{k} names a colour that does not exist"));
    }

    let s = &f.style;
    if let Some(l) = &s.layout {
        if l.ends_with(".layout") {
            // A layout file of the theme's own, next to it.
            match file.and_then(Path::parent).map(|d| d.join(l)) {
                Some(p) => match std::fs::read_to_string(&p) {
                    Ok(text) => {
                        t.layout = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| id.to_string());
                        t.layout_src = Some((text, Some(p.clone())));
                        t.sources.push(p);
                    }
                    Err(e) => t.warnings.push(format!("{id}: style.layout {}: {e}", user::pretty(&p))),
                },
                None => t.warnings.push(format!("{id}: style.layout \"{l}\": a built-in theme cannot read files")),
            }
        } else {
            let known = crate::ui::tree::available();
            if known.iter().any(|(n, _)| n == l) {
                t.layout = l.clone();
                t.layout_src = None;
            } else {
                let names: Vec<&str> = known.iter().map(|(n, _)| n.as_str()).collect();
                t.warnings.push(format!("{id}: style.layout \"{l}\" is not a layout ({}; yours go in {})", names.join(", "), user::pretty(&crate::ui::tree::layouts_dir())));
            }
        }
    }
    if let Some(tree) = &f.layout.tree {
        t.layout = id.to_string();
        t.layout_src = Some((tree.clone(), None));
    }
    for (name, table) in &f.panels {
        let mut opts = vec![];
        flatten(table, "", &mut opts, &mut |e| t.warnings.push(format!("{id}: panels.{name}.{e}")));
        t.panels.entry(name.to_ascii_lowercase()).or_default().extend(opts);
    }
    let mut texts = vec![];
    flatten(&f.text, "", &mut texts, &mut |e| t.warnings.push(format!("{id}: text.{e}")));
    for (k, v) in texts {
        if text::default(&k).is_none() {
            let keys = text::keys();
            let near = user::nearest(&k, &keys).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
            t.warnings.push(format!("{id}: text.{k} is not a text the TUI draws{near}; `cosmo-nerd-tui theme texts` lists them"));
        } else {
            t.texts.insert(k, v);
        }
    }
    if let Some(b) = &s.border {
        match Border::parse(b) {
            Some(b) => t.border = b,
            None => t.warnings.push(format!("{id}: style.border \"{b}\" is unknown")),
        }
    }
    if let Some(i) = &s.icons {
        match Icons::parse(i) {
            Some(i) => t.icons = i,
            None => t.warnings.push(format!("{id}: style.icons \"{i}\" is unknown (nerd, unicode, ascii)")),
        }
    }
    match &s.spinner {
        Some(SpinnerIn::Named(n)) => match spinner_named(n) {
            Some(v) => t.spinner = v.into_iter().map(String::from).collect(),
            None => t.warnings.push(format!("{id}: style.spinner \"{n}\" is unknown")),
        },
        Some(SpinnerIn::Frames(v)) if !v.is_empty() => t.spinner = v.clone(),
        _ => {}
    }
    if let Some(fps) = s.spinner_fps {
        t.spinner_fps = fps.clamp(0.5, 30.);
    }
    if let Some([a, b]) = &s.bar {
        t.bar = (a.clone(), b.clone());
    }
    if let Some(c) = &s.titles {
        t.upper_titles = c.eq_ignore_ascii_case("upper");
    }
    apply_tabs(&mut t.tabs, id, &f.tabs, &mut t.warnings);
    if let Some(b) = &s.banner {
        t.banner = (!b.trim().is_empty()).then(|| b.clone());
    }
    for (k, v) in &f.glyphs {
        t.glyphs.insert(k.to_ascii_lowercase(), v.clone());
    }
}

/// A TOML table as `key = value` strings; tables inside become `a.b`.
fn flatten(table: &toml::Table, prefix: &str, out: &mut Vec<(String, String)>, warn: &mut dyn FnMut(String)) {
    for (k, v) in table {
        let key = format!("{prefix}{k}");
        match v {
            toml::Value::String(s) => out.push((key, s.clone())),
            toml::Value::Integer(n) => out.push((key, n.to_string())),
            toml::Value::Float(n) => out.push((key, n.to_string())),
            toml::Value::Boolean(b) => out.push((key, b.to_string())),
            toml::Value::Table(t) => flatten(t, &format!("{key}."), out, warn),
            _ => warn(format!("{key}: a text, number or true/false")),
        }
    }
}

fn apply_tabs(tabs: &mut Tabs, id: &str, f: &TabsIn, warnings: &mut Vec<String>) {
    let mut warn = |w: String| warnings.push(format!("{id}: tabs.{w}"));
    if let Some(p) = &f.position {
        match p.trim().to_ascii_lowercase().as_str() {
            "layout" | "auto" | "default" => tabs.position = TabPos::Layout,
            "top" => tabs.position = TabPos::Top,
            "bottom" => tabs.position = TabPos::Bottom,
            "left" => tabs.position = TabPos::Left,
            "right" => tabs.position = TabPos::Right,
            "hidden" | "none" | "off" => tabs.position = TabPos::Hidden,
            _ => warn(format!("position \"{p}\" is not one of layout, top, bottom, left, right, hidden")),
        }
    }
    if let Some(a) = &f.align {
        match a.trim().to_ascii_lowercase().as_str() {
            "start" | "left" | "top" => tabs.align = Some(TabAlign::Start),
            "center" | "centre" | "middle" => tabs.align = Some(TabAlign::Center),
            "end" | "right" | "bottom" => tabs.align = Some(TabAlign::End),
            _ => warn(format!("align \"{a}\" is not one of start, center, end")),
        }
    }
    if let Some(s) = &f.style {
        match s.trim().to_ascii_lowercase().as_str() {
            "block" => tabs.look = TabLook::Block,
            "underline" => tabs.look = TabLook::Underline,
            "brackets" => tabs.look = TabLook::Brackets,
            _ => warn(format!("style \"{s}\" is not one of block, underline, brackets")),
        }
    }
    if f.icons.is_some() {
        tabs.icons = f.icons;
    }
    if f.numbers.is_some() {
        tabs.numbers = f.numbers;
    }
    if let Some(order) = &f.order {
        let mut v: Vec<String> = vec![];
        for o in order {
            let o = o.trim().to_ascii_lowercase();
            if !TAB_IDS.contains(&o.as_str()) {
                warn(format!("order: \"{o}\" is not a tab ({})", TAB_IDS.join(", ")));
            } else if !v.contains(&o) {
                v.push(o);
            }
        }
        if v.is_empty() {
            warn("order names no tab; all of them stay".into());
        } else {
            tabs.order = v;
        }
    }
    for (k, v) in &f.labels {
        let k = k.trim().to_ascii_lowercase();
        if TAB_IDS.contains(&k.as_str()) {
            tabs.labels.insert(k, v.clone());
        } else {
            warn(format!("labels.{k} is not a tab ({})", TAB_IDS.join(", ")));
        }
    }
}

fn read_art(t: &Theme, a: &ArtIn, file: Option<&Path>) -> Result<Option<Art>> {
    let lookup = |n: &str| t.colors.get(n).copied();
    let fit = a.fit.as_deref().map(Fit::parse).unwrap_or_default();
    let anchor = a.anchor.as_deref().map(Anchor::parse).unwrap_or_default();
    let rel = |p: &str| -> Result<PathBuf> {
        let p = Path::new(p);
        if p.is_absolute() {
            return Ok(p.to_path_buf());
        }
        let dir = file.and_then(Path::parent).ok_or_else(|| anyhow!("a built-in theme cannot load files"))?;
        Ok(dir.join(p))
    };
    if a.pixels.is_some() || a.frames.is_some() {
        let mut legend = HashMap::new();
        for (k, v) in &a.legend {
            let mut chars = k.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => {
                    legend.insert(c, Paint::parse(v));
                }
                _ => return Err(anyhow!("legend keys are single characters, not \"{k}\"")),
            }
        }
        let maps: Vec<&String> = a.pixels.iter().chain(a.frames.iter().flatten()).collect();
        let frames = maps.into_iter().map(|m| art::pixel_map(m, &legend, &lookup)).collect::<Result<Vec<_>>>()?;
        return Ok(Some(Art::Pixels(Sprite { frames, fps: a.fps.unwrap_or(0.), fit, anchor })));
    }
    if let Some(img) = &a.image {
        let frames = art::load_picture(&rel(img)?)?;
        let fps = a.fps.unwrap_or(if frames.len() > 1 { 8. } else { 0. });
        return Ok(Some(Art::Pixels(Sprite { frames, fps, fit, anchor })));
    }
    let text = match (&a.text, &a.text_file) {
        (Some(s), _) => Some(s.clone()),
        (None, Some(p)) => Some(std::fs::read_to_string(rel(p)?)?),
        _ => None,
    };
    if let Some(text) = text {
        let color = match a.color.as_deref().map(Paint::parse) {
            Some(p) => p.resolve(lookup),
            None => None,
        };
        return Ok(Some(Art::Text(TextArt { frames: art::text_frames(&text), fps: a.fps.unwrap_or(0.), color, anchor })));
    }
    Err(anyhow!("give pixels, frames, image, text or text_file"))
}

// ---- glyphs -----------------------------------------------------------------

/// Every glyph name a theme can override (`[glyphs]`).
pub const GLYPHS: &[&str] = &[
    "agent", "session", "terminal", "worktree", "branch", "folder", "diagram", "code", "neovim", "screen", "radar", "merge", "ok", "warn", "err", "info", "queued", "working",
    "waiting", "waiting_agent", "idle", "done", "failed", "stopped", "node", "edge", "arrow", "bullet", "sep_left", "sep_right", "cap_left", "cap_right",
    "clock", "cpu", "mic", "search", "plus", "close", "star", "heart", "rocket", "planet", "help", "keyboard", "theme", "browser", "dirty", "ahead", "project",
];

pub fn glyph_names() -> &'static [&'static str] {
    GLYPHS
}

fn default_glyph(icons: Icons, name: &str) -> &'static str {
    match icons {
        Icons::Nerd => match name {
            "agent" => "\u{f06a9}",
            "session" => "\u{f442}",
            "terminal" => "\u{f120}",
            "worktree" => "\u{f418}",
            "branch" => "\u{e0a0}",
            "folder" => "\u{f07b}",
            "diagram" => "\u{f0e8}",
            "code" => "\u{f121}",
            "neovim" => "\u{e62b}",
            "screen" => "\u{f108}",
            "project" => "\u{f0ae}",
            "radar" => "\u{f0437}",
            "merge" => "\u{e727}",
            "ok" | "done" => "\u{f00c}",
            "warn" => "\u{f071}",
            "err" | "failed" => "\u{f057}",
            "info" => "\u{f05a}",
            "queued" | "clock" => "\u{f017}",
            "working" => "\u{f013}",
            "waiting" => "\u{f0f3}",
            "waiting_agent" => "\u{f252}",
            "idle" => "\u{f186}",
            "stopped" => "\u{f04d}",
            "node" => "\u{f096}",
            "edge" => "\u{f178}",
            "arrow" => "\u{f105}",
            "bullet" => "•",
            "sep_left" => "\u{e0b0}",
            "sep_right" => "\u{e0b2}",
            "cap_left" => "\u{e0b6}",
            "cap_right" => "\u{e0b4}",
            "cpu" => "\u{f4bc}",
            "mic" => "\u{f130}",
            "search" => "\u{f002}",
            "plus" => "\u{f067}",
            "close" => "\u{f00d}",
            "star" => "\u{f005}",
            "heart" => "\u{f004}",
            "rocket" => "\u{f135}",
            "planet" => "\u{f0ac}",
            "help" => "\u{f059}",
            "keyboard" => "\u{f11c}",
            "theme" => "\u{f1fc}",
            "browser" => "\u{f08e}",
            "dirty" => "\u{f040}",
            "ahead" => "\u{f062}",
            _ => "\u{fffd}",
        },
        Icons::Unicode => match name {
            "agent" => "◉",
            "session" => "❯",
            "terminal" => "▸",
            "worktree" | "branch" => "⎇",
            "folder" => "▤",
            "diagram" => "◇",
            "code" => "⌨",
            "neovim" => "ℕ",
            "screen" => "▭",
            "project" => "▤",
            "radar" => "◎",
            "merge" => "⑂",
            "ok" | "done" => "✓",
            "warn" => "▲",
            "err" | "failed" => "✗",
            "info" => "ℹ",
            "queued" | "clock" => "◷",
            "working" => "●",
            "waiting" => "◆",
            "waiting_agent" => "◇",
            "idle" => "○",
            "stopped" => "■",
            "node" => "□",
            "edge" => "→",
            "arrow" => "›",
            "bullet" => "•",
            "sep_left" | "cap_right" => "▌",
            "sep_right" | "cap_left" => "▐",
            "cpu" => "▦",
            "mic" => "♪",
            "search" => "⌕",
            "plus" => "+",
            "close" => "×",
            "star" => "★",
            "heart" => "♥",
            "rocket" => "↟",
            "planet" => "◍",
            "help" => "?",
            "keyboard" => "⌨",
            "theme" => "◐",
            "browser" => "⊕",
            "dirty" => "±",
            "ahead" => "↑",
            _ => "\u{fffd}",
        },
        Icons::Ascii => match name {
            "agent" => "@",
            "session" => ">",
            "terminal" => "$",
            "worktree" | "branch" => "Y",
            "folder" => "#",
            "diagram" => "<>",
            "code" => "{}",
            "neovim" => "N",
            "screen" => "[]",
            "project" => "#",
            "radar" => "(o)",
            "merge" => "Y",
            "ok" | "done" => "+",
            "warn" => "!",
            "err" | "failed" => "x",
            "info" => "i",
            "queued" | "clock" => "~",
            "working" => "*",
            "waiting" => "?",
            "waiting_agent" => "%",
            "idle" => "o",
            "stopped" => "-",
            "node" => "[]",
            "edge" => "->",
            "arrow" => ">",
            "bullet" => "*",
            "sep_left" | "sep_right" | "cap_left" | "cap_right" => "|",
            "cpu" => "cpu",
            "mic" => "mic",
            "search" => "/",
            "plus" => "+",
            "close" => "x",
            "star" => "*",
            "heart" => "<3",
            "rocket" => "^",
            "planet" => "o",
            "help" => "?",
            "keyboard" => "kbd",
            "theme" => "%",
            "browser" => "www",
            "dirty" => "~",
            "ahead" => "^",
            _ => "\u{fffd}",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_theme_loads_cleanly() {
        for (id, _) in BUILTIN {
            let t = Theme::builtin(id).unwrap_or_else(|e| panic!("{id}: {e:#}"));
            assert!(t.warnings.is_empty(), "{id}: {:?}", t.warnings);
            for c in COLORS {
                assert!(t.try_c(c).is_some(), "{id} has no {c}");
            }
            assert!(LAYOUTS.contains(&t.layout.as_str()));
        }
    }

    #[test]
    fn a_child_palette_recolours_inherited_art() {
        let (orbit, arcade) = (Theme::builtin("orbit").unwrap(), Theme::builtin("arcade").unwrap());
        let body = |t: &Theme| match t.art("mascot") {
            Some(Art::Pixels(s)) => s.frames[0].px.iter().flatten().copied().find(|c| *c == t.c("accent")),
            _ => None,
        };
        assert_eq!(body(&orbit), Some(orbit.c("accent")));
        assert_eq!(body(&arcade), Some(arcade.c("accent")), "the arcade planet is pink");
    }

    #[test]
    fn every_glyph_has_a_default_in_every_set() {
        for set in [Icons::Nerd, Icons::Unicode, Icons::Ascii] {
            for g in GLYPHS {
                assert_ne!(default_glyph(set, g), "\u{fffd}", "{g} in {set:?}");
            }
        }
    }

    #[test]
    fn a_user_theme_inherits_and_overrides() {
        let dir = std::env::temp_dir().join(format!("cnt-theme-{}", std::process::id()));
        let tdir = dir.join("themes").join("mine");
        std::fs::create_dir_all(&tdir).unwrap();
        std::fs::write(
            tdir.join("theme.toml"),
            r##"
[meta]
name = "Mine"
inherits = "kosmos"
[palette]
accent = "#00ff00"
skin = "#ffd0b0"
hair = "accent"
[style]
icons = "ascii"
[glyphs]
agent = "(^_^)"
[art.mascot]
pixels = """
.hh.
hssh
.ss.
"""
legend = { h = "hair", s = "skin" }
"##,
        )
        .unwrap();
        // SAFETY: tests that read the config folder run one at a time (paths::TEST_LOCK).
        let _g = paths::TEST_LOCK.lock().unwrap();
        unsafe { std::env::set_var(paths::ENV, &dir) };
        let t = Theme::load("mine").unwrap();
        unsafe { std::env::remove_var(paths::ENV) };
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        assert_eq!(t.name, "Mine");
        assert_eq!(t.c("accent"), Rgb(0, 255, 0));
        assert_eq!(t.c("hair"), Rgb(0, 255, 0), "names resolve after the fixed colours");
        assert_eq!(t.c("bg"), Theme::builtin("kosmos").unwrap().c("bg"), "the rest comes from the parent");
        assert_eq!(t.glyph("agent"), "(^_^)");
        assert_eq!(t.glyph("ok"), "+");
        let Some(Art::Pixels(s)) = t.art("mascot") else { panic!("mascot") };
        assert_eq!(s.frames[0].get(1, 0), Some(Rgb(0, 255, 0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tabs_settings_parse_and_name_mistakes() {
        let mut tabs = Tabs::default();
        let mut w = vec![];
        let f: ThemeFile = toml::from_str(
            r#"
[tabs]
position = "left"
align = "end"
style = "underline"
numbers = true
order = ["code", "Sessions", "code", "nope"]
labels = { sessions = "Crew", sidebar = "x" }
"#,
        )
        .unwrap();
        apply_tabs(&mut tabs, "t", &f.tabs, &mut w);
        assert_eq!(tabs.position, TabPos::Left);
        assert_eq!(tabs.align, Some(TabAlign::End));
        assert_eq!(tabs.look, TabLook::Underline);
        assert_eq!(tabs.numbers, Some(true));
        assert_eq!(tabs.order, vec!["code".to_string(), "sessions".to_string()], "deduplicated, unknown dropped, case ignored");
        assert_eq!(tabs.labels.get("sessions").map(String::as_str), Some("Crew"));
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w.iter().any(|w| w.contains("nope")) && w.iter().any(|w| w.contains("sidebar")));
        let bad: ThemeFile = toml::from_str("[tabs]\nposition = \"diagonal\"\nstyle = \"wavy\"\n").unwrap();
        apply_tabs(&mut tabs, "t", &bad.tabs, &mut w);
        assert_eq!(tabs.position, TabPos::Left, "a bad value keeps what was there");
        assert_eq!(w.len(), 4);
    }
}
