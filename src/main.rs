//! cosmo-nerd-tui: Cosmo in the terminal.
//!
//! ```text
//! cosmo-nerd-tui [FOLDER] [--theme ID] [--layout NAME] [--tab sessions|code|diagrams|screens]
//! cosmo-nerd-tui --preview [LAYOUT]          made-up data, for themes and layouts
//! cosmo-nerd-tui theme | layout | keys …     see --help
//! cosmo-nerd-tui --gallery OUT.json [--size 140x42]
//! ```

// Parts of the core are kept for what the app grows into (and its tests).
#![allow(dead_code)]

mod app;
mod automate;
mod cli;
mod config;
mod core;
mod live;
mod paths;
mod theme;
mod ui;

use anyhow::{Context, Result, bail};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::io::Write;
use std::path::PathBuf;
use theme::Theme;
use app::reason;
use ui::model::{Menu, Model, Tab};
use ui::mouse::Act;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Cosmo's background core: this program, started by itself with no
    // screen; it owns the agents' terminals so they outlive the TUI (and
    // the desktop app uses the same one).
    if args.first().map(String::as_str) == Some("--pty-daemon") {
        let dir = std::env::var_os("COSMO_PTYD_DIR").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(cosmo_core::ptyd::default_dir);
        return cosmo_core::ptyd::server::run(&dir);
    }
    match args.first().map(String::as_str) {
        Some("theme") => return theme_command(&args[1..]),
        Some("layout") => return layout_command(&args[1..]),
        Some("keys") => return keys_command(),
        Some("-h" | "--help" | "help") => {
            out(HELP);
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("cosmo-nerd-tui {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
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
        Some("project") => Tab::Project,
        Some("sessions") | None => Tab::Sessions,
        Some(other) => bail!("no tab named {other}: sessions, code, diagrams, screens or project"),
    };
    let theme = opt("--theme").unwrap_or(config.theme.clone());
    let preview = args.iter().any(|a| a == "--preview");
    let layout = opt("--preview").or(opt("--layout")).or(config.layout.clone());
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
    if preview {
        return app::preview(theme, layout, tab, config.fps, config.mouse, keymap, key_warnings);
    }
    // The folder: the one named, else this one.
    let takes_value = ["--theme", "--layout", "--tab", "--size", "--gallery"];
    let folder = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && !(*i > 0 && takes_value.contains(&args[i - 1].as_str()))).map(|(_, a)| PathBuf::from(a));
    let root = match folder {
        Some(f) => f,
        None => std::env::current_dir().context("the current folder")?,
    };
    // Claude's hooks and the agents call Cosmo's `cosmo` command.
    cli::setup();
    app::run(&root, theme, layout, tab, &config, keymap, key_warnings)
}

const HELP: &str = "cosmo-nerd-tui: Cosmo in the terminal

usage:
  cosmo-nerd-tui [FOLDER]            the workspace in FOLDER (else this folder)
      --theme ID                     a theme (else config.toml's)
      --layout NAME                  a layout (else the theme's)
      --tab sessions|code|diagrams|screens
  cosmo-nerd-tui --preview [LAYOUT]  made-up data, to try themes and layouts
  cosmo-nerd-tui theme [list | path | new ID [FROM] | copy BUILTIN [ID] | check ID | texts [ID]]
  cosmo-nerd-tui layout [list | path | show NAME | new NAME [FROM] | check NAME | pieces]
  cosmo-nerd-tui keys                every key, as config.toml sets them

Enter goes into a pane (the chat, an agent's terminal, Neovim), which
then gets the keys; Esc or the prefix (ctrl+\\) comes out. ctrl+k opens the
command palette, : the command line, :help lists the commands. Docs: docs/themes.md, docs/layouts.md, docs/config.md.
";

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
    o.push_str("# quit = [\"ctrl+c\", \"ctrl+q\"] under [keys], add = \"+\" under [keys.diagram].\n\n");
    o.push_str(&format!("prefix = {:?}  # top level, not under [keys]: out of any pane (the chat, an agent's terminal, Neovim)\n", km.prefix.spec()));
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
            "project" => Tab::Project,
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

