//! cosmo-nerd-tui: Cosmo in the terminal.
//!
//! For now it shows the layout templates with made-up data:
//!
//! ```text
//! cosmo-nerd-tui [--preview [LAYOUT]] [--theme ID] [--tab sessions|code|diagrams|screens]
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
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use std::time::{Duration, Instant};
use theme::Theme;
use ui::model::{Model, Tab};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
    if let Some(l) = &layout
        && !theme::LAYOUTS.contains(&l.as_str())
    {
        bail!("no layout named {l}: {}", theme::LAYOUTS.join(", "));
    }
    preview(theme, layout, tab, config.fps)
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
    ui::layouts::draw(t, layout, m, area, &mut buf);
    if m.tab == Tab::Diagrams
        && let Some(doc) = m.doc.as_mut()
        && doc.view == Default::default()
    {
        let c = m.canvas.get();
        doc.fit(c.width, c.height);
        buf = Buffer::empty(area);
        ui::layouts::draw(t, layout, m, area, &mut buf);
    }
    ui::snapshot::capture(&buf, t)
}

/// The templates, live: Tab switches tabs, t themes, l layouts, j/k
/// sessions; on a diagram the mouse drags boxes, the wheel zooms.
fn preview(theme_id: String, layout: Option<String>, tab: Tab, fps: u32) -> Result<()> {
    let themes: Vec<String> = theme::available().into_iter().map(|(id, _)| id).collect();
    let mut ti = themes.iter().position(|t| *t == theme_id).unwrap_or(0);
    let mut t = Theme::load(&theme_id)?;
    let mut layout = layout;
    let mut m = Model::demo(tab, 0.);
    let mut fitted = false;
    let mut terminal = ratatui::init();
    execute!(std::io::stdout(), EnableMouseCapture)?;
    let start = Instant::now();
    let frame = Duration::from_millis(1000 / fps.clamp(1, 60) as u64);
    let result = (|| -> Result<()> {
        loop {
            m.secs = start.elapsed().as_secs_f64();
            let lay = layout.clone().unwrap_or(t.layout.clone());
            terminal.draw(|f| ui::layouts::draw(&t, &lay, &m, f.area(), f.buffer_mut()))?;
            if m.tab == Tab::Diagrams && !fitted {
                let c = m.canvas.get();
                if let Some(d) = m.doc.as_mut() {
                    d.fit(c.width, c.height);
                }
                fitted = true;
                continue;
            }
            if !event::poll(frame)? {
                continue;
            }
            let c = m.canvas.get();
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release && m.modal.is_some() => {
                    if k.code == KeyCode::Char('y') {
                        // The demo's layoff: everyone running is stopped.
                        for s in m.sessions.iter_mut().filter(|s| s.state.live()) {
                            s.state = ui::model::State::Stopped;
                            s.last = "Laid off".into();
                        }
                    }
                    if matches!(k.code, KeyCode::Char('y') | KeyCode::Char('n') | KeyCode::Esc) {
                        m.modal = None;
                    }
                }
                Event::Key(k) if k.kind != KeyEventKind::Release && m.cmdline.is_some() => {
                    let text = m.cmdline.as_mut().expect("open");
                    match k.code {
                        KeyCode::Esc => m.cmdline = None,
                        KeyCode::Backspace if text.is_empty() => m.cmdline = None,
                        KeyCode::Backspace => _ = text.pop(),
                        KeyCode::Tab => {
                            if let Some(first) = core::commands::complete(text).first() {
                                *text = first.name.to_string();
                            }
                        }
                        KeyCode::Char(c) => text.push(c),
                        KeyCode::Enter => {
                            let line = m.cmdline.take().unwrap_or_default();
                            match core::commands::parse(&line) {
                                Ok(core::commands::Command::Layoff) => m.modal = Some(m.layoff_modal(&t)),
                                Ok(core::commands::Command::Quit { .. }) => return Ok(()),
                                Ok(core::commands::Command::Layout(l)) => {
                                    layout = Some(l);
                                    fitted = false;
                                }
                                Ok(core::commands::Command::Theme(id)) => {
                                    if let Ok(nt) = Theme::load(&id) {
                                        t = nt;
                                    }
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
                Event::Key(k) if k.kind != KeyEventKind::Release && k.code == KeyCode::Char(':') => m.cmdline = Some(String::new()),
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
                    match k.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Char('c') if ctrl => return Ok(()),
                        KeyCode::Tab => {
                            let next = match m.tab {
                                Tab::Sessions => Tab::Code,
                                Tab::Code => Tab::Diagrams,
                                Tab::Diagrams => Tab::Screens,
                                Tab::Screens => Tab::Sessions,
                            };
                            m.set_tab(next);
                        }
                        KeyCode::Char('t') if m.tab != Tab::Diagrams => {
                            ti = (ti + 1) % themes.len();
                            t = Theme::load(&themes[ti])?;
                        }
                        KeyCode::Char('l') => {
                            let cur = layout.clone().unwrap_or(t.layout.clone());
                            let i = theme::LAYOUTS.iter().position(|l| *l == cur).unwrap_or(0);
                            layout = Some(theme::LAYOUTS[(i + 1) % theme::LAYOUTS.len()].to_string());
                            fitted = false;
                        }
                        KeyCode::Char('j') | KeyCode::Down if m.tab == Tab::Sessions => m.selected = (m.selected + 1) % m.sessions.len(),
                        KeyCode::Char('k') | KeyCode::Up if m.tab == Tab::Sessions => m.selected = (m.selected + m.sessions.len() - 1) % m.sessions.len(),
                        code if m.tab == Tab::Diagrams => {
                            if let Some(d) = m.doc.as_mut() {
                                match code {
                                    KeyCode::Char('u') => _ = d.undo(),
                                    KeyCode::Char('r') => _ = d.redo(),
                                    KeyCode::Char('L') => d.arrange(),
                                    KeyCode::Char('x') | KeyCode::Delete => _ = d.delete_picked(),
                                    KeyCode::Char('t') => _ = d.cycle_type(),
                                    KeyCode::Char('f') => d.fit(c.width, c.height),
                                    KeyCode::Char('a') => {
                                        let ty = d.node_types()[0];
                                        d.add_node(ty, "New box", 4, 2);
                                    }
                                    KeyCode::Char('c') => {
                                        if let ui::model::Pick::Node(id) = d.pick.clone() {
                                            d.linking = Some(id);
                                        }
                                    }
                                    KeyCode::Char('n') => d.cycle_pick(false),
                                    KeyCode::Char('N') => d.cycle_pick(true),
                                    KeyCode::Left => _ = d.nudge(-1, 0),
                                    KeyCode::Right => _ = d.nudge(1, 0),
                                    KeyCode::Up => _ = d.nudge(0, -1),
                                    KeyCode::Down => _ = d.nudge(0, 1),
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Event::Mouse(ev) if m.tab == Tab::Diagrams => {
                    let (col, row) = (ev.column as i32 - c.x as i32, ev.row as i32 - c.y as i32);
                    let inside = col >= 0 && row >= 0 && col < c.width as i32 && row < c.height as i32;
                    if let Some(d) = m.doc.as_mut() {
                        match ev.kind {
                            MouseEventKind::Down(MouseButton::Left) if inside => d.press(col, row),
                            MouseEventKind::Drag(MouseButton::Left) => _ = d.drag_to(col, row),
                            MouseEventKind::Up(MouseButton::Left) => d.release(),
                            MouseEventKind::ScrollUp if inside => d.view.zoom(1.15, col, row),
                            MouseEventKind::ScrollDown if inside => d.view.zoom(1. / 1.15, col, row),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    })();
    _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}
