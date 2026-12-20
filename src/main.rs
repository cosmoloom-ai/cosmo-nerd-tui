//! cosmo-nerd-tui: Cosmo in the terminal.
//!
//! For now it shows the layout templates with made-up data:
//!
//! ```text
//! cosmo-nerd-tui [--preview [LAYOUT]] [--theme ID] [--tab sessions|code|diagrams|screens]
//! cosmo-nerd-tui theme [list | path | new ID [FROM] | copy BUILTIN [ID] | check ID]
//! cosmo-nerd-tui --gallery OUT.json [--size 140x42]
//! ```

// The engine and most of the editing model are not called yet: the app is
// wired to them once a layout is approved.
#![allow(dead_code)]

mod config;
mod core;
mod paths;
mod theme;
mod ui;

use anyhow::{Context, Result, bail};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use theme::Theme;
use ui::model::{Level, Menu, MenuItem, Model, Run, State, Tab};
use ui::mouse::Act;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("theme") => return theme_command(&args[1..]),
        Some("layout") => return layout_command(&args[1..]),
        Some("keys") => return keys_command(),
        _ => {}
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).filter(|v| !v.starts_with("--")).cloned();
    let (config, warning) = config::Config::load();
    if let Some(w) = warning {
        eprintln!("cosmo-nerd-tui: {w}");
    }
    if let Some(out) = opt("--gallery") {
        let (cols, rows) = opt("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().ok(), b.parse().ok()))).and_then(|(a, b)| a.zip(b)).unwrap_or((140, 42));
        return gallery(&out, cols, rows);
    }
    let tab = match opt("--tab").as_deref() {
        Some("code") => Tab::Code,
        Some("diagrams") => Tab::Diagrams,
        Some("screens") => Tab::Screens,
        Some("sessions") | None => Tab::Sessions,
        Some(other) => bail!("no tab named {other}: sessions, code, diagrams or screens"),
    };
    let theme = opt("--theme").unwrap_or(config.theme.clone());
    let layout = opt("--preview").or(config.layout.clone());
    if let Some(l) = &layout {
        let known = ui::tree::available();
        if !known.iter().any(|(n, _)| n == l) {
            bail!("no layout named {l}: {}", known.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "));
        }
    }
    let (keymap, key_warnings) = config.keymap();
    for w in &key_warnings {
        eprintln!("cosmo-nerd-tui: config.toml: {w}");
    }
    preview(theme, layout, tab, config.fps, config.mouse, keymap, key_warnings)
}

/// `cosmo-nerd-tui theme …`: list, make, copy and check themes.
fn theme_command(args: &[String]) -> Result<()> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let made = |file: PathBuf, id: &str| {
        println!("made {}", file.display());
        println!();
        println!("  try it:  cosmo-nerd-tui --theme {id}");
        println!("  edit it while that runs: it redraws on every save.");
        println!("  check:   cosmo-nerd-tui theme check {id}");
    };
    match a[..] {
        [] | ["list"] => {
            for (id, yours) in theme::available() {
                match Theme::load(&id) {
                    Ok(t) => {
                        let warn = if t.warnings.is_empty() { String::new() } else { format!("  ({} warnings: theme check {id})", t.warnings.len()) };
                        println!("{id:<14} {:<8} {:<9} {}{warn}", t.layout, if yours { "yours" } else { "built-in" }, t.name);
                    }
                    Err(e) => println!("{id:<14} cannot be read: {e:#}"),
                }
            }
            println!("\nyours go in {}", theme::user::pretty(&paths::themes_dir()));
        }
        ["path"] => println!("{}", paths::themes_dir().display()),
        ["new", id] => made(theme::user::scaffold(id, theme::BASE)?, id),
        ["new", id, from] | ["new", id, "--from" | "from", from] => made(theme::user::scaffold(id, from)?, id),
        ["copy", id] => made(theme::user::copy_builtin(id, id)?, id),
        ["copy", id, new] => made(theme::user::copy_builtin(id, new)?, new),
        ["check", id] => {
            let t = Theme::load(id)?;
            let from = t.file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| "built-in".into());
            if t.warnings.is_empty() {
                println!("{id}: fine ({from})");
            } else {
                for w in &t.warnings {
                    println!("{w}");
                }
                bail!("{id}: {} to fix ({from})", if t.warnings.len() == 1 { "1 thing".to_string() } else { format!("{} things", t.warnings.len()) });
            }
        }
        ["texts"] | ["texts", _] => {
            let t = match a.get(1) {
                Some(id) => Theme::load(id)?,
                None => Theme::load(&config::Config::load().0.theme)?,
            };
            let mut o = String::from("# Every text on screen: put any of these under [text] in a theme.\n# {name} is filled in; {name:02} pads with zeros, {name:<8} with spaces.\n# A key ending in _one is used when the number is 1.\n");
            let mut family = "";
            for k in theme::text::keys() {
                let f = k.split('.').next().unwrap_or("");
                if f != family {
                    family = f;
                    o.push_str(&format!("\n[text.{f}]\n"));
                }
                let v = t.text(k);
                let mark = if Some(v.as_str()) == theme::text::default(k) { "" } else { "  # the theme's" };
                o.push_str(&format!("{} = {:?}{mark}\n", &k[f.len() + 1..], v));
            }
            out(&o);
        }
        _ => bail!("usage: cosmo-nerd-tui theme [list | path | new ID [FROM] | copy BUILTIN [ID] | check ID | texts [ID]]"),
    }
    Ok(())
}

/// `cosmo-nerd-tui layout …`: list, show, make and check layouts.
fn layout_command(args: &[String]) -> Result<()> {
    use ui::tree::{self, Layout};
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let base = || Theme::load(&config::Config::load().0.theme);
    match a[..] {
        [] | ["list"] => {
            for (name, yours) in tree::available() {
                let from = if yours { tree::user_file(&name).map(|f| theme::user::pretty(&f)).unwrap_or_default() } else { "built-in".into() };
                let t = base()?;
                let warn = match Layout::load(&name, &t) {
                    Ok(l) if l.warnings.is_empty() => String::new(),
                    Ok(l) => format!("  ({} warnings: layout check {name})", l.warnings.len()),
                    Err(e) => format!("  cannot be read: {}", reason(&e)),
                };
                println!("{name:<12} {from}{warn}");
            }
            println!("\nyours go in {}", theme::user::pretty(&tree::layouts_dir()));
        }
        ["path"] => println!("{}", tree::layouts_dir().display()),
        ["show", name] => out(&tree::source_text(name)?),
        ["new", name] | ["new", name, _] => {
            let from = a.get(2).copied().unwrap_or("orbit");
            let file = tree::scaffold(name, from)?;
            println!("made {}", file.display());
            println!();
            println!("  use it:  layout = \"{name}\" in config.toml, or :layout {name}");
            println!("  in a theme: [style] layout = \"{name}\"");
            println!("  edit it while the app runs: it redraws on every save.");
            println!("  check:   cosmo-nerd-tui layout check {name}");
        }
        ["check", name] => {
            let l = Layout::load(name, &base()?)?;
            let from = l.file.as_ref().map(|f| theme::user::pretty(f)).unwrap_or_else(|| "built-in".into());
            if l.warnings.is_empty() {
                println!("{name}: fine ({from})");
            } else {
                for w in &l.warnings {
                    println!("{w}");
                }
                bail!("{name}: {} to fix ({from})", if l.warnings.len() == 1 { "1 thing".to_string() } else { format!("{} things", l.warnings.len()) });
            }
        }
        ["pieces"] => out(&ui::pieces::describe()),
        _ => bail!("usage: cosmo-nerd-tui layout [list | path | show NAME | new NAME [FROM] | check NAME | pieces]"),
    }
    Ok(())
}

/// `cosmo-nerd-tui keys`: every action, its keys, and the hints.
fn keys_command() -> Result<()> {
    use core::keymap::{ACTIONS, HINT_KEYS};
    let (config, _) = config::Config::load();
    let (km, warnings) = config.keymap();
    let mut o = String::new();
    for w in &warnings {
        o.push_str(&format!("# config.toml: {w}\n"));
    }
    o.push_str("# What keys do. Put any of these in config.toml to change it:\n");
    o.push_str("# quit = [\"q\", \"ctrl+c\"] under [keys], add = \"+\" under [keys.diagram].\n\n");
    o.push_str(&format!("prefix = {:?}  # top level, not under [keys]: it comes first while an agent or Neovim has the keyboard\n", km.prefix.spec()));
    let mut section = "";
    for (sec, action, _, about) in ACTIONS {
        if *sec != section {
            section = sec;
            o.push_str(&format!("\n[keys.{sec}]\n"));
        } else if action == &"quit" {
            o.push_str("[keys]\n");
        }
        let name = if sec.is_empty() { action.to_string() } else { format!("{sec}.{action}") };
        let keys: Vec<String> = km.specs(&name).iter().map(|k| format!("{k:?}")).collect();
        o.push_str(&format!("{action:<10} = [{}]  # {about}\n", keys.join(", ")));
    }
    o.push_str("\n# [hints]: which hints each tab's status line shows, in order.\n");
    o.push_str("[hints]\n");
    for tab in theme::TAB_IDS {
        let t = match *tab {
            "code" => Tab::Code,
            "diagrams" => Tab::Diagrams,
            "screens" => Tab::Screens,
            _ => Tab::Sessions,
        };
        let ids: Vec<String> = km.hints(t).into_iter().map(|(_, h)| format!("{h:?}")).collect();
        o.push_str(&format!("{tab} = [{}]\n", ids.join(", ")));
    }
    let all: Vec<&str> = HINT_KEYS.iter().map(|(h, _)| *h).collect();
    o.push_str(&format!("# hints there are: {}\n", all.join(", ")));
    o.push_str("\n# [aliases]: commands of your own, as ship = \"standup\" (then :ship).\n");
    out(&o);
    Ok(())
}

/// Prints `s`; a closed pipe (`| head`) is not an error.
fn out(s: &str) {
    _ = std::io::stdout().write_all(s.as_bytes());
}

/// Every built-in theme on its own layout, and the base layout in each
/// theme, as frames a web page can play.
fn gallery(out: &str, cols: u16, rows: u16) -> Result<()> {
    let mut shots = vec![];
    let mut add_with = |id: String, t: &Theme, layout: &str, tab: Tab, frames: usize, setup: &dyn Fn(&mut Model, &Theme)| -> Result<()> {
        let mut m = Model::demo(tab, 0.);
        setup(&mut m, t);
        let mut v = vec![];
        for i in 0..frames {
            m.secs = i as f64 * 0.2;
            v.push(render(t, layout, &mut m, cols, rows));
        }
        shots.push(serde_json::json!({ "id": id, "theme": t.id, "theme_name": t.name, "layout": layout, "tab": format!("{tab:?}").to_lowercase(), "fps": 5, "frames": v }));
        Ok(())
    };
    let mut add = |id: String, t: &Theme, layout: &str, tab: Tab, frames: usize| add_with(id, t, layout, tab, frames, &|_, _| {});
    for (id, _) in theme::BUILTIN {
        let t = Theme::builtin(id)?;
        let layout = t.layout.clone();
        add(format!("{id}-sessions"), &t, &layout, Tab::Sessions, 20)?;
        add(format!("{id}-code"), &t, &layout, Tab::Code, 1)?;
        add(format!("{id}-diagrams"), &t, &layout, Tab::Diagrams, 6)?;
        if layout != "orbit" {
            add(format!("{id}-on-orbit"), &t, "orbit", Tab::Sessions, 1)?;
        }
    }
    add("orbit-screens".into(), &Theme::builtin("orbit")?, "orbit", Tab::Screens, 1)?;
    drop(add);
    let orbit = Theme::builtin("orbit")?;
    add_with("orbit-command".into(), &orbit, "orbit", Tab::Sessions, 1, &|m, _| m.cmdline = Some("st".into()))?;
    add_with("orbit-layoff".into(), &orbit, "orbit", Tab::Sessions, 6, &|m, t| m.modal = Some(m.layoff_modal(t)))?;
    let arcade = Theme::builtin("arcade")?;
    add_with("arcade-layoff".into(), &arcade, "arcade", Tab::Sessions, 6, &|m, t| m.modal = Some(m.layoff_modal(t)))?;
    // The mouse: a right click's menu with the pointer on an item, the
    // theme picker, a hovered key hint.
    let point_at = |m: &Model, t: &Theme, layout: &str, want: &Act| {
        let mut buf = Buffer::empty(Rect::new(0, 0, cols, rows));
        ui::layouts::draw_named(t, layout, m, buf.area, &mut buf);
        if let Some((r, _)) = m.hits.all().into_iter().find(|(_, a)| a == want) {
            m.hits.pointer.set(Some((r.x + r.width / 2, r.y)));
        }
    };
    add_with("orbit-menu".into(), &orbit, "orbit", Tab::Sessions, 1, &|m, t| {
        m.selected = 2;
        m.menu = Some(m.session_menu(t, 2, (20, 18)));
        point_at(m, t, "orbit", &Act::Item(1));
    })?;
    add_with("orbit-themes".into(), &orbit, "orbit", Tab::Sessions, 1, &|m, t| {
        let mut mn = Menu::themes(t);
        mn.sel = 0;
        m.menu = Some(mn);
        point_at(m, t, "orbit", &Act::Item(2));
    })?;
    add_with("orbit-hover".into(), &orbit, "orbit", Tab::Sessions, 1, &|m, t| point_at(m, t, "orbit", &Act::Session(1)))?;
    // The tabs moved by the theme.
    let with_tabs = |base: &Theme, f: &dyn Fn(&mut theme::Tabs)| {
        let mut t = base.clone();
        f(&mut t.tabs);
        t
    };
    let t = with_tabs(&orbit, &|tb| {
        tb.position = theme::TabPos::Bottom;
        tb.look = theme::TabLook::Brackets;
    });
    add_with("orbit-tabs-bottom".into(), &t, "orbit", Tab::Code, 1, &|_, _| {})?;
    let t = with_tabs(&orbit, &|tb| tb.position = theme::TabPos::Left);
    add_with("orbit-tabs-left".into(), &t, "orbit", Tab::Diagrams, 1, &|_, _| {})?;
    let t = with_tabs(&arcade, &|tb| {
        tb.position = theme::TabPos::Top;
        tb.align = Some(theme::TabAlign::Start);
        tb.numbers = Some(true);
        tb.order = ["code", "sessions", "diagrams"].map(String::from).to_vec();
    });
    add_with("arcade-tabs-top".into(), &t, "arcade", Tab::Sessions, 1, &|_, _| {})?;
    let kosmos = Theme::builtin("kosmos")?;
    let t = with_tabs(&kosmos, &|tb| {
        tb.position = theme::TabPos::Right;
        tb.look = theme::TabLook::Underline;
        tb.labels = [("sessions", "Экипаж"), ("code", "Код"), ("diagrams", "Схемы"), ("screens", "Экраны")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    });
    add_with("kosmos-tabs-right".into(), &t, "cockpit", Tab::Sessions, 1, &|_, _| {})?;
    // Themes of your own (the gallery is made with the examples installed).
    for (id, yours) in theme::available() {
        if yours && let Ok(t) = Theme::load(&id) {
            let layout = t.layout.clone();
            add_with(format!("{id}-sessions"), &t, &layout, Tab::Sessions, 16, &|_, _| {})?;
            add_with(format!("{id}-themes"), &t, &layout, Tab::Sessions, 1, &|m, t| {
                m.menu = Some(Menu::themes(t));
            })?;
        }
    }
    let all = serde_json::json!({ "cols": cols, "rows": rows, "shots": shots });
    let mut chars = std::collections::BTreeSet::new();
    ui::snapshot::chars(&all, &mut chars);
    std::fs::write(out, serde_json::to_string(&all)?).with_context(|| out.to_string())?;
    std::fs::write(format!("{out}.chars.txt"), chars.into_iter().collect::<String>())?;
    eprintln!("wrote {out}");
    Ok(())
}

/// One frame; a diagram is fitted to its canvas the first time.
fn render(t: &Theme, layout: &str, m: &mut Model, cols: u16, rows: u16) -> serde_json::Value {
    let area = Rect::new(0, 0, cols, rows);
    let mut buf = Buffer::empty(area);
    ui::layouts::draw_named(t, layout, m, area, &mut buf);
    if m.tab == Tab::Diagrams
        && let Some(doc) = m.doc.as_mut()
        && doc.view == Default::default()
    {
        let c = m.canvas.get();
        doc.fit(c.width, c.height);
        buf = Buffer::empty(area);
        ui::layouts::draw_named(t, layout, m, area, &mut buf);
    }
    ui::snapshot::capture(&buf, t)
}

/// The templates, live, with made-up data. Keys as in the app (without
/// the prefix), and the mouse: click, double-click, right-click, wheel.
fn preview(theme_id: String, layout: Option<String>, tab: Tab, fps: u32, mouse: bool, keymap: core::keymap::Keymap, key_warnings: Vec<String>) -> Result<()> {
    let mut d = Demo::new(Theme::load(&theme_id)?, layout, tab, keymap);
    if let Some(w) = key_warnings.first() {
        d.m.say(Level::Warn, format!("config.toml: {w}"));
    }
    let mut terminal = ratatui::init();
    if mouse {
        execute!(std::io::stdout(), EnableMouseCapture)?;
    }
    let frame = Duration::from_millis(1000 / fps.clamp(1, 60) as u64);
    let result = (|| -> Result<()> {
        while !d.quit {
            d.m.secs = d.start.elapsed().as_secs_f64();
            terminal.draw(|f| ui::layouts::draw(&d.t, &d.lay, &d.m, f.area(), f.buffer_mut()))?;
            d.pointer_shape();
            if d.m.tab == Tab::Diagrams && !d.fitted {
                let c = d.m.canvas.get();
                if let Some(doc) = d.m.doc.as_mut() {
                    doc.fit(c.width, c.height);
                }
                d.fitted = true;
                continue;
            }
            d.watch();
            if !event::poll(frame)? {
                continue;
            }
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => d.key(k.code, k.modifiers),
                Event::Mouse(ev) => d.mouse(ev),
                _ => {}
            }
        }
        Ok(())
    })();
    if d.shape {
        print!("\x1b]22;default\x1b\\");
    }
    _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

/// The preview's state: the made-up model and what the keys and the
/// mouse do to it. The app does the same through the engine.
struct Demo {
    t: Theme,
    /// The layout asked for (`--preview`, `:layout`, `l`); else the theme's.
    layout: Option<String>,
    /// The layout drawn: the last good one while a file is half-written.
    lay: ui::tree::Layout,
    m: Model,
    fitted: bool,
    quit: bool,
    /// A box on the canvas is being dragged.
    dragging: bool,
    last_click: Option<(Instant, Act)>,
    /// The theme's files as last read (live reload).
    stamp: Vec<(PathBuf, Option<SystemTime>)>,
    watched: Instant,
    /// The pointer is a hand (OSC 22).
    shape: bool,
    start: Instant,
}

impl Demo {
    fn new(t: Theme, layout: Option<String>, tab: Tab, keymap: core::keymap::Keymap) -> Demo {
        let mut m = Model::demo(tab, 0.);
        m.keymap = keymap;
        m.set_tab(tab);
        let mut d = Demo {
            stamp: vec![],
            lay: ui::tree::Layout::fallback(),
            t,
            layout,
            m,
            fitted: false,
            quit: false,
            dragging: false,
            last_click: None,
            watched: Instant::now(),
            shape: false,
            start: Instant::now(),
        };
        d.load_layout();
        d.stamp = d.files();
        d.warnings();
        d
    }

    fn layout_name(&self) -> String {
        self.layout.clone().unwrap_or(self.t.layout.clone())
    }

    /// The theme's files and the layout's: what live reload watches.
    fn files(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        let mut v = theme::user::stamp(&self.t);
        if let Some(f) = &self.lay.file {
            v.push((f.clone(), std::fs::metadata(f).and_then(|m| m.modified()).ok()));
        }
        v
    }

    /// Loads the layout asked for; on a mistake, says it and keeps the last.
    fn load_layout(&mut self) -> bool {
        let name = self.layout_name();
        match ui::tree::Layout::load(&name, &self.t) {
            Ok(l) => {
                if let Some(w) = l.warnings.first() {
                    let more = if l.warnings.len() > 1 { format!(" (+{} more: layout check {name})", l.warnings.len() - 1) } else { String::new() };
                    self.m.say(Level::Warn, format!("{w}{more}"));
                }
                self.lay = l;
                self.fitted = false;
                true
            }
            Err(e) => {
                self.m.say(Level::Err, format!("layout {name}: {} (still showing the last good one)", reason(&e)));
                false
            }
        }
    }

    fn warnings(&mut self) {
        if let Some(w) = self.t.warnings.first() {
            let more = if self.t.warnings.len() > 1 { format!(" (+{} more: theme check {})", self.t.warnings.len() - 1, self.t.id) } else { String::new() };
            self.m.say(Level::Warn, format!("{w}{more}"));
        }
    }

    fn set_theme(&mut self, t: Theme) {
        self.t = t;
        self.fitted = false;
        self.load_layout();
        self.stamp = self.files();
    }

    fn use_theme(&mut self, id: &str) -> bool {
        match Theme::load(id) {
            Ok(t) => {
                self.set_theme(t);
                true
            }
            Err(e) => {
                self.m.say(Level::Err, format!("{id}: {}", reason(&e)));
                false
            }
        }
    }

    /// Reads the theme again when one of its files changed.
    fn watch(&mut self) {
        if self.watched.elapsed() < Duration::from_millis(400) || self.stamp.is_empty() {
            return;
        }
        self.watched = Instant::now();
        let now = self.files();
        if now == self.stamp {
            return;
        }
        let theme_changed = now.iter().filter(|(f, _)| Some(f) != self.lay.file.as_ref()).ne(self.stamp.iter().filter(|(f, _)| Some(f) != self.lay.file.as_ref()));
        self.stamp = now;
        if !theme_changed {
            if self.load_layout() && self.lay.warnings.is_empty() {
                self.m.say(Level::Ok, format!("layout {} reloaded", self.lay.name));
            }
            self.stamp = self.files();
            return;
        }
        match Theme::load(&self.t.id) {
            Ok(t) => {
                self.set_theme(t);
                if self.t.warnings.is_empty() {
                    self.m.say(Level::Ok, format!("{} reloaded", self.t.name));
                } else {
                    self.warnings();
                }
            }
            // Half-typed files happen while editing: keep drawing the last good one.
            Err(e) => self.m.say(Level::Err, format!("{}: {} (still showing the last good one)", self.t.id, reason(&e))),
        }
    }

    /// A hand over buttons, in terminals that can (OSC 22; others ignore it).
    fn pointer_shape(&mut self) {
        let want = self.m.hits.over_button();
        if want != self.shape {
            self.shape = want;
            print!("\x1b]22;{}\x1b\\", if want { "pointer" } else { "default" });
            _ = std::io::stdout().flush();
        }
    }

    /// The next tab in the theme's order (a hidden one goes to the first).
    fn next_tab(&mut self, back: bool) {
        let order = ui::layouts::tab_order(&self.t);
        let n = order.len();
        let next = match order.iter().position(|t| *t == self.m.tab) {
            Some(i) if back => order[(i + n - 1) % n],
            Some(i) => order[(i + 1) % n],
            None => order[0],
        };
        self.m.set_tab(next);
    }

    fn step_session(&mut self, by: isize) {
        let n = self.m.sessions.len() as isize;
        if n > 0 {
            self.m.selected = (self.m.selected as isize + by).rem_euclid(n) as usize;
            self.m.sel_worktree = None;
        }
    }

    fn key(&mut self, code: KeyCode, mods: KeyModifiers) {
        let km = self.m.keymap.clone();
        if self.m.modal.is_some() {
            if km.is("question.yes", code, mods) {
                self.layoff();
            } else if km.is("question.no", code, mods) {
                self.m.modal = None;
            }
            return;
        }
        if let Some(mn) = &self.m.menu {
            match km.action("menu", code, mods) {
                Some("close") => self.close_menu(false),
                Some("up") => self.menu_move(-1),
                Some("down") => self.menu_move(1),
                Some("pick") => self.menu_run(mn.sel),
                _ => {
                    if let KeyCode::Char(c) = code
                        && let Some(i) = mn.items.iter().position(|it| it.key == Some(c))
                    {
                        self.menu_run(i);
                    }
                }
            }
            return;
        }
        if let Some(text) = self.m.cmdline.as_mut() {
            match code {
                KeyCode::Esc => self.m.cmdline = None,
                KeyCode::Backspace if text.is_empty() => self.m.cmdline = None,
                KeyCode::Backspace => _ = text.pop(),
                KeyCode::Tab => {
                    if let Some(first) = core::commands::complete(text).first() {
                        *text = first.name.to_string();
                    }
                }
                KeyCode::Char(c) => text.push(c),
                KeyCode::Enter => {
                    let line = self.m.cmdline.take().unwrap_or_default();
                    self.command(&line);
                }
                _ => {}
            }
            return;
        }
        // The diagram tab's own keys come first there.
        if self.m.tab == Tab::Diagrams
            && let Some(a) = km.action("diagram", code, mods)
        {
            return self.diagram_action(a);
        }
        if let Some(a) = km.action("", code, mods) {
            self.action(a);
        }
    }

    /// What an action of `[keys]` does.
    fn action(&mut self, a: &str) {
        let tab = self.m.tab;
        match a {
            "quit" => self.quit = true,
            "command" => self.m.cmdline = Some(String::new()),
            "help" => self.m.menu = Some(Menu::help(&self.t, &self.m.keymap.aliases)),
            "next_tab" => self.next_tab(false),
            "prev_tab" => self.next_tab(true),
            "tab1" | "tab2" | "tab3" | "tab4" => {
                let i = a.as_bytes()[3] as usize - b'1' as usize;
                if let Some(tab) = ui::layouts::tab_order(&self.t).get(i) {
                    self.m.set_tab(*tab);
                }
            }
            "themes" => self.m.menu = Some(Menu::themes(&self.t)),
            "layout" => {
                let all = ui::tree::available();
                let cur = self.layout_name();
                let i = all.iter().position(|(l, _)| *l == cur).map_or(0, |i| i + 1);
                if let Some((next, _)) = all.get(i % all.len().max(1)) {
                    self.layout = Some(next.clone());
                    self.load_layout();
                    self.stamp = self.files();
                }
            }
            "new" if tab == Tab::Sessions => self.m.cmdline = Some("hire ".into()),
            "code" if tab == Tab::Sessions => self.m.set_tab(Tab::Code),
            "open_file" if tab == Tab::Code => self.m.cmdline = Some("e ".into()),
            "down" if tab == Tab::Sessions => self.step_session(1),
            "up" if tab == Tab::Sessions => self.step_session(-1),
            "down" if tab == Tab::Screens => self.m.sel_screen = (self.m.sel_screen + 1) % self.m.screens.len().max(1),
            "up" if tab == Tab::Screens => self.m.sel_screen = (self.m.sel_screen + self.m.screens.len().max(1) - 1) % self.m.screens.len().max(1),
            "open" if tab == Tab::Screens => {
                if let Some((name, _)) = self.m.screens.get(self.m.sel_screen).cloned() {
                    self.command(&format!("screen {name}"));
                }
            }
            _ => {}
        }
    }

    /// What an action of `[keys.diagram]` does.
    fn diagram_action(&mut self, a: &str) {
        let c = self.m.canvas.get();
        let Some(d) = self.m.doc.as_mut() else { return };
        match a {
            "undo" => _ = d.undo(),
            "redo" => _ = d.redo(),
            "arrange" => d.arrange(),
            "delete" => _ = d.delete_picked(),
            "type" => _ = d.cycle_type(),
            "fit" => d.fit(c.width, c.height),
            "add" => {
                let ty = d.node_types()[0];
                d.add_node(ty, "New box", 4, 2);
            }
            "connect" => {
                if let ui::model::Pick::Node(id) = d.pick.clone() {
                    d.linking = Some(id);
                }
            }
            "next_box" => d.cycle_pick(false),
            "prev_box" => d.cycle_pick(true),
            "save" => self.m.say(Level::Ok, "saved (the app writes it to the workspace)"),
            "rename" => self.m.say(Level::Info, "rename: in the app, type the new name"),
            "left" => _ = d.nudge(-1, 0),
            "right" => _ = d.nudge(1, 0),
            "up" => _ = d.nudge(0, -1),
            "down" => _ = d.nudge(0, 1),
            _ => {}
        }
    }

    /// An action by its full name: "quit", "diagram.add".
    fn run_action(&mut self, a: &str) {
        match a.strip_prefix("diagram.") {
            Some(a) => self.diagram_action(a),
            None => self.action(a),
        }
    }

    /// A clicked key hint: what pressing its key does.
    fn hint(&mut self, id: &str) {
        match id {
            "prefix" => {
                let p = self.m.keymap.prefix.label();
                self.m.say(Level::Info, format!("In the app, {p} comes first: agents and Neovim get every other key"));
            }
            "tabs" => self.next_tab(false),
            "switch" | "pick" => self.action("down"),
            id => {
                if let Some((_, actions)) = core::keymap::HINT_KEYS.iter().find(|(h, _)| *h == id)
                    && let Some(a) = actions.first()
                {
                    self.run_action(a);
                }
            }
        }
    }

    fn command(&mut self, line: &str) {
        use core::commands::Command as C;
        let cmd = match core::commands::parse_with(line, &self.m.keymap.aliases) {
            Ok(c) => c,
            Err(e) => return self.m.say(Level::Err, e),
        };
        let m = &mut self.m;
        match cmd {
            C::Hire { agent, prompt } => {
                let agent = agent.unwrap_or_else(|| "Claude Code".into());
                let title = if prompt.is_empty() { "New session".to_string() } else { prompt };
                let n = m.sessions.len() + 1;
                m.sessions.push(ui::model::SessionRow { id: format!("r{n}"), title: title.clone(), agent: agent.clone(), state: State::Working, branch: Some(format!("task-{n}")), context: Some(0.02), turns: 0, last: "Starting".into(), unseen: false });
                m.selected = n - 1;
                m.sel_worktree = None;
                m.set_tab(Tab::Sessions);
                m.say(Level::Ok, format!("hired {agent}: {title}"));
            }
            C::Fire => match m.sessions.get_mut(m.selected) {
                Some(s) if s.state.live() => {
                    s.state = State::Stopped;
                    s.last = "Fired".into();
                    let title = s.title.clone();
                    m.say(Level::Ok, format!("fired: {title} (the session stays; :rehire)"));
                }
                _ => m.say(Level::Warn, "that agent is not running"),
            },
            C::Layoff => {
                if m.sessions.iter().any(|s| s.state.live()) {
                    m.modal = Some(m.layoff_modal(&self.t));
                } else {
                    m.say(Level::Info, "nobody is running");
                }
            }
            C::Rehire => match m.sessions.get_mut(m.selected) {
                Some(s) if !s.state.live() => {
                    s.state = State::Working;
                    s.last = "Back at work".into();
                    let title = s.title.clone();
                    m.say(Level::Ok, format!("rehired: {title}"));
                }
                _ => m.say(Level::Info, "it is still working"),
            },
            C::Standup => m.menu = Some(m.standup(&self.t)),
            C::Edit { file, line } => {
                if let Some(f) = file {
                    m.code_file = f;
                }
                if let Some(l) = line {
                    m.code_cursor = (l as usize, 1);
                }
                m.set_tab(Tab::Code);
            }
            C::Radar => {
                let items = m.radar.iter().map(|r| MenuItem { danger: r.conflict, ..MenuItem::new(format!("{} ⇄ {}", r.a, r.b), format!("{}{}", r.file, if r.conflict { " · conflict" } else { "" }), None, Run::Command(format!("edit {}", r.file))) }).collect();
                m.menu = Some(Menu::new(self.t.text("menu.radar"), items, None));
            }
            C::Diagram { .. } => {
                m.set_tab(Tab::Diagrams);
                m.say(Level::Info, "a new diagram: the app saves it in the workspace");
            }
            C::Screen(name) => m.say(Level::Ok, format!("{name}: the app opens it in your default browser")),
            C::Theme(None) => m.menu = Some(Menu::themes(&self.t)),
            C::Theme(Some(id)) => {
                if self.use_theme(&id) {
                    let name = self.t.name.clone();
                    self.m.say(Level::Ok, format!("theme: {name}"));
                }
            }
            C::ThemeNew { id, from } => {
                let from = from.unwrap_or_else(|| self.t.id.clone());
                match theme::user::scaffold(&id, &from) {
                    Ok(file) => {
                        if self.use_theme(&id) {
                            self.m.say(Level::Ok, format!("made {}: edit it, it redraws as you save", theme::user::pretty(&file)));
                        }
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            C::Layout(l) => {
                self.layout = Some(l);
                self.load_layout();
                self.stamp = self.files();
            }
            C::Trust => m.say(Level::Ok, "trusted: agents may run here"),
            C::Help => m.menu = Some(Menu::help(&self.t, &m.keymap.aliases)),
            C::Quit { .. } => self.quit = true,
        }
    }

    fn layoff(&mut self) {
        let mut n = 0;
        for s in self.m.sessions.iter_mut().filter(|s| s.state.live()) {
            s.state = State::Stopped;
            s.last = "Laid off".into();
            n += 1;
        }
        self.m.modal = None;
        self.m.say(Level::Ok, format!("laid off {n} agents; their sessions stay"));
    }

    fn menu_move(&mut self, by: isize) {
        let Some(mn) = self.m.menu.as_mut() else { return };
        let n = mn.items.len() as isize;
        if n == 0 {
            return;
        }
        mn.sel = (mn.sel as isize + by).clamp(0, n - 1) as usize;
        self.menu_preview();
    }

    /// In the theme picker, the picked theme shows at once.
    fn menu_preview(&mut self) {
        let Some(mn) = &self.m.menu else { return };
        if mn.revert.is_none() {
            return;
        }
        if let Some(Run::Theme(id)) = mn.items.get(mn.sel).map(|i| i.run.clone())
            && id != self.t.id
            && let Ok(t) = Theme::load(&id)
        {
            self.set_theme(t);
        }
    }

    fn close_menu(&mut self, keep: bool) {
        if let Some(mn) = self.m.menu.take()
            && !keep
            && let Some(id) = mn.revert
            && id != self.t.id
        {
            self.use_theme(&id);
        }
    }

    fn menu_run(&mut self, i: usize) {
        let Some(run) = self.m.menu.as_ref().and_then(|mn| mn.items.get(i)).map(|it| it.run.clone()) else { return };
        self.close_menu(true);
        match run {
            Run::Command(c) => self.command(&c),
            Run::Action(a) => self.run_action(&a),
            Run::Session(s) => {
                self.m.selected = s;
                self.m.sel_worktree = None;
                self.m.set_tab(Tab::Sessions);
            }
            Run::Theme(id) => {
                if self.use_theme(&id) {
                    let name = self.t.name.clone();
                    self.m.say(Level::Ok, format!("theme: {name}"));
                }
            }
            Run::Type(text) => self.m.cmdline = Some(text),
        }
    }

    /// The canvas cell under a screen cell.
    fn canvas_at(&self, x: u16, y: u16) -> (i32, i32) {
        let c = self.m.canvas.get();
        (x as i32 - c.x as i32, y as i32 - c.y as i32)
    }

    fn mouse(&mut self, ev: MouseEvent) {
        let (x, y) = (ev.column, ev.row);
        self.m.hits.pointer.set(Some((x, y)));
        let hit = self.m.hits.at(x, y).map(|(_, a)| a);
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(act) = hit else { return };
                let double = matches!(&self.last_click, Some((when, a)) if *a == act && when.elapsed() < Duration::from_millis(400));
                self.last_click = if double { None } else { Some((Instant::now(), act.clone())) };
                self.click(act, x, y, double);
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if self.m.modal.is_some() {
                    return;
                }
                self.close_menu(false);
                self.m.cmdline = None;
                match hit {
                    Some(Act::Session(i)) => {
                        self.m.selected = i;
                        self.m.menu = Some(self.m.session_menu(&self.t, i, (x, y)));
                    }
                    Some(Act::Screen(i)) => {
                        self.m.sel_screen = i;
                        self.m.menu = Some(self.m.screen_menu(&self.t, i, (x, y)));
                    }
                    Some(Act::Canvas) => {
                        let (col, row) = self.canvas_at(x, y);
                        if let Some(d) = self.m.doc.as_mut() {
                            d.press(col, row);
                            d.release();
                            if matches!(d.pick, ui::model::Pick::Node(_)) {
                                self.m.menu = Some(self.m.node_menu(&self.t, (x, y)));
                            }
                        }
                    }
                    _ => {}
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => {
                let (col, row) = self.canvas_at(x, y);
                if let Some(d) = self.m.doc.as_mut() {
                    d.drag_to(col, row);
                }
            }
            MouseEventKind::Up(MouseButton::Left) if self.dragging => {
                self.dragging = false;
                if let Some(d) = self.m.doc.as_mut() {
                    d.release();
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = ev.kind == MouseEventKind::ScrollUp;
                let by = if up { -1 } else { 1 };
                match hit {
                    Some(Act::Item(_) | Act::Away) => self.menu_move(by),
                    Some(Act::Session(_)) if self.m.menu.is_none() => self.step_session(by),
                    Some(Act::Diagram(_)) => self.m.sel_diagram = (self.m.sel_diagram as isize + by).clamp(0, self.m.diagrams.len() as isize - 1) as usize,
                    Some(Act::Screen(_)) => self.m.sel_screen = (self.m.sel_screen as isize + by).clamp(0, self.m.screens.len() as isize - 1) as usize,
                    Some(Act::Canvas) => {
                        let (col, row) = self.canvas_at(x, y);
                        if let Some(d) = self.m.doc.as_mut() {
                            d.view.zoom(if up { 1.15 } else { 1. / 1.15 }, col, row);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn click(&mut self, act: Act, x: u16, y: u16, double: bool) {
        if self.m.modal.is_some() {
            match act {
                Act::Answer(k) if k == self.m.keymap.answers().0 => self.layoff(),
                Act::Answer(_) => self.m.modal = None,
                _ => {}
            }
            return;
        }
        if self.m.menu.is_some() {
            match act {
                Act::Item(i) => self.menu_run(i),
                _ => self.close_menu(false),
            }
            return;
        }
        if self.m.cmdline.is_some() {
            if let Act::Complete(name) = &act {
                let needs_more = core::commands::lookup(name).is_some_and(|s| s.usage.starts_with('<'));
                if needs_more {
                    self.m.cmdline = Some(format!("{name} "));
                } else {
                    self.m.cmdline = None;
                    self.command(name);
                }
                return;
            }
            self.m.cmdline = None;
        }
        match act {
            Act::Tab(t) => self.m.set_tab(t),
            Act::Session(i) => {
                self.m.selected = i;
                self.m.sel_worktree = None;
                if double {
                    self.m.set_tab(Tab::Sessions);
                }
            }
            Act::Worktree(i) => {
                self.m.sel_worktree = Some(i);
                if double {
                    self.m.set_tab(Tab::Code);
                }
            }
            Act::Radar(i) => {
                if let Some(r) = self.m.radar.get(i).cloned() {
                    self.m.sel_worktree = self.m.worktrees.iter().position(|w| w.branch == r.a);
                    self.m.code_file = r.file.clone();
                    self.m.set_tab(Tab::Code);
                    self.m.say(if r.conflict { Level::Err } else { Level::Warn }, format!("{} and {} both change {}", r.a, r.b, r.file));
                }
            }
            Act::Diagram(i) => self.m.sel_diagram = i,
            Act::Screen(i) => {
                self.m.sel_screen = i;
                if double && let Some((name, _)) = self.m.screens.get(i).cloned() {
                    self.command(&format!("screen {name}"));
                }
            }
            Act::Key(k) => self.hint(&k),
            Act::Run(c) => self.command(&c),
            Act::AddNode(ty) => {
                if let Some(d) = self.m.doc.as_mut() {
                    d.add_node(&ty, "New box", 4, 2);
                }
            }
            Act::Canvas => {
                let (col, row) = self.canvas_at(x, y);
                if let Some(d) = self.m.doc.as_mut() {
                    d.press(col, row);
                    self.dragging = true;
                }
            }
            // In the app, the program in the pane gets the click.
            Act::Pane | Act::Answer(_) | Act::Complete(_) | Act::Item(_) | Act::Away => {}
        }
    }
}

/// Why a theme could not be read, in one line: for a TOML mistake, where
/// it is and what is wrong.
fn reason(e: &anyhow::Error) -> String {
    let root = e.root_cause().to_string();
    let lines: Vec<&str> = root.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with(' ') && !l.contains('|')).collect();
    match lines.split_first() {
        Some((first, rest)) if first.starts_with("TOML parse error at ") => {
            let at = first.trim_start_matches("TOML parse error at ");
            format!("{at}: {}", rest.first().copied().unwrap_or("cannot be read"))
        }
        _ => theme::user::pretty_text(&format!("{e:#}")).lines().next().unwrap_or_default().to_string(),
    }
}
