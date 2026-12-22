//! The app's loop: keys, the mouse and the command line, the menus, the
//! questions, and what each of them does. [`run`] runs it on a workspace;
//! [`preview`] on made-up data, for themes and layouts.

use crate::core;
use crate::theme::{self, Theme};
use crate::ui;
mod chat;
mod control;
mod extras;
mod features;
mod sheets;
mod crews;
mod ask;
mod launch;

pub use control::start as control_server;

use crate::live::Live;
use features::{Done, Lists, Pending};
use crate::ui::model::{Focus, Level, Menu, MenuItem, Modal, Model, Run, State, Tab};
use crate::ui::mouse::Act;
use anyhow::Result;
use ratatui::crossterm::event::{self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::{Position, Rect};
use ratatui::text::Line;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The templates with made-up data, for themes and layouts. Keys as in
/// the app (without the prefix), and the mouse.
pub fn preview(theme_id: String, layout: Option<String>, tab: Tab, fps: u32, mouse: bool, keymap: core::keymap::Keymap, key_warnings: Vec<String>) -> Result<()> {
    let mut app = App::new(Theme::load(&theme_id)?, layout, tab, keymap, None);
    if let Some(w) = key_warnings.first() {
        app.m.say(Level::Warn, format!("config.toml: {w}"));
    }
    run_loop(&mut app, mouse, fps)
}

/// The app on the workspace at `root`.
pub fn run(root: &Path, theme_id: String, layout: Option<String>, tab: Tab, cfg: &crate::config::Config, keymap: core::keymap::Keymap, key_warnings: Vec<String>) -> Result<()> {
    let t = Theme::load(&theme_id)?;
    let live = Live::open(root, &t, cfg)?;
    // Plugins' startup commands, once (off this thread).
    let ctx = cosmo_core::plugin_runtime::Context::for_workspace(live.e.root());
    std::thread::spawn(move || cosmo_core::plugin_runtime::run_startup(&cosmo_core::user_plugins::Home::user(), &ctx));
    let mut app = App::new(t, layout, tab, keymap, Some(live));
    app.cfg = Some(cfg.clone());
    if !cfg.art {
        app.t.drop_art();
    }
    if let Some(w) = key_warnings.first() {
        app.m.say(Level::Warn, format!("config.toml: {w}"));
    }
    if !crate::cli::ready() {
        app.m.say(Level::Warn, app.t.text("notice.no_cli"));
    }
    run_loop(&mut app, cfg.mouse, cfg.fps)
}

fn run_loop(app: &mut App, mouse: bool, fps: u32) -> Result<()> {
    let mut terminal = ratatui::init();
    if mouse {
        _ = execute!(std::io::stdout(), EnableMouseCapture);
    }
    // The kitty keyboard protocol, where the terminal has it: keys it would
    // send alike come apart (shift+esc from esc, shift+enter from enter).
    // Panes get their keys encoded again, the way each program asked.
    let kitty = matches!(ratatui::crossterm::terminal::supports_keyboard_enhancement(), Ok(true));
    if kitty {
        use ratatui::crossterm::event::{KeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
        _ = execute!(std::io::stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
    }
    // The legacy Windows console has no bracketed paste: pasted text then
    // comes as typed keys, which works too.
    _ = execute!(std::io::stdout(), EnableBracketedPaste);
    let idle = |app: &App| Duration::from_millis(1000 / app.cfg.as_ref().map_or(fps, |c| c.fps).clamp(1, 60) as u64);
    // While a program has the keyboard its screen keeps up with typing.
    let busy = Duration::from_millis(16);
    let result = (|| -> Result<()> {
        while !app.quit {
            app.m.secs = app.start.elapsed().as_secs_f64();
            app.m.still = app.cfg.as_ref().is_some_and(|c| !c.animations);
            app.m.normal_tabs = app.cfg.as_ref().is_none_or(|c| c.normal_mode_tabs);
            app.finish_jobs();
            app.project_tick();
            app.control();
            app.sync();
            app.m.cursor.set(None);
            app.m.program_cursor.set(None);
            app.m.term_area.set(Rect::default());
            app.m.code_area.set(Rect::default());
            let setting = app.cfg.as_ref().map_or_else(|| "block".to_string(), |c| c.cursor.clone());
            let mut want = (ui::cursor::Shape::Block, false);
            terminal.draw(|f| {
                ui::layouts::draw(&app.t, &app.lay, &app.m, f.area(), f.buffer_mut());
                want = ui::cursor::want(&setting, app.m.program_cursor.get());
                // A cursor that moved shows at once, as one typed with.
                let at = app.m.cursor.get();
                if at != app.blink_at {
                    app.blink_at = at;
                    app.blink_from = Instant::now();
                }
                if let Some((x, y)) = at
                    && (!want.1 || ui::cursor::lit(app.blink_from.elapsed()))
                {
                    f.set_cursor_position(Position { x, y });
                }
            })?;
            app.pointer_shape();
            if app.cursor_style != Some(want.0) {
                app.cursor_style = Some(want.0);
                _ = execute!(std::io::stdout(), ui::cursor::style(want.0));
            }
            if app.m.tab == Tab::Diagrams && !app.fitted {
                let c = app.m.canvas.get();
                if let Some(doc) = app.m.doc.as_mut() {
                    doc.fit(c.width, c.height);
                }
                app.fitted = true;
                continue;
            }
            if app.cfg.as_ref().is_none_or(|c| c.live_reload) {
                app.watch();
            }
            let mut wait = if app.m.inside { busy } else { idle(app) };
            if want.1 && app.blink_at.is_some() {
                // The next blink, however slow the frames.
                wait = wait.min(ui::cursor::until_toggle(app.blink_from.elapsed()));
            }
            if !event::poll(wait)? {
                continue;
            }
            // Everything that is waiting, then one frame.
            loop {
                match event::read()? {
                    Event::Key(k) => app.key_event(k),
                    Event::Mouse(ev) => app.mouse(ev),
                    Event::Paste(text) => app.paste(&text),
                    _ => {}
                }
                if app.quit || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        Ok(())
    })();
    if let Some(l) = app.live.as_mut() {
        l.close(&mut app.m, app.lights_out);
    }
    if app.shape {
        print!("\x1b]22;default\x1b\\");
    }
    if kitty {
        _ = execute!(std::io::stdout(), ratatui::crossterm::event::PopKeyboardEnhancementFlags);
    }
    _ = execute!(std::io::stdout(), DisableMouseCapture, DisableBracketedPaste, ratatui::crossterm::cursor::SetCursorStyle::DefaultUserShape);
    ratatui::restore();
    result
}

/// A question waiting for its answer: what yes does.
#[derive(Clone, Debug)]
enum Confirm {
    Layoff,
    /// Trust the folder, then run this command line.
    Trust(String),
    Quit,
    /// Only a message: no question.
    Info,
    /// An agent's request: yes approves, no denies (an inbox item's id).
    Approve(String),
    DropWorktree { path: PathBuf, force: bool },
    Discard { cwd: PathBuf, path: String },
    StopPort(u32),
    DeleteAutomation(String),
    /// The plugin read last (`extra.plugin`).
    InstallPlugin,
    RemovePlugin(String),
    /// The workspace's Manifest goes (agents work without rules).
    ClearManifest,
    /// A crew goes (its sessions stay).
    DeleteCrew(String),
}

/// The app's state: the model, and what the keys and the mouse do to it,
/// through the engine ([`Live`]), or to made-up data in a preview.
pub struct App {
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
    /// The diagram's view held by the mouse (an empty place, or the middle
    /// button): where the pointer was.
    panning: Option<(u16, u16)>,
    last_click: Option<(Instant, Act)>,
    /// The theme's files as last read (live reload).
    stamp: Vec<(PathBuf, Option<SystemTime>)>,
    watched: Instant,
    /// The pointer is a hand (OSC 22).
    shape: bool,
    /// The cursor shape sent last (sent again only when it changes).
    cursor_style: Option<ui::cursor::Shape>,
    /// Where the cursor was and since when it showed: Cosmo blinks it.
    blink_at: Option<(u16, u16)>,
    blink_from: Instant,
    start: Instant,
    /// The workspace, when this is the app (None: a preview).
    live: Option<Live>,
    /// What the question on screen does when answered yes.
    confirm: Option<Confirm>,
    /// A mouse button went down in a program's pane: it gets the drag.
    pane_drag: Option<MouseButton>,
    /// Leaving stops every agent and the background core too.
    lights_out: bool,
    /// Work done off the UI thread, back to be applied.
    jobs: (std::sync::mpsc::Sender<Done>, std::sync::mpsc::Receiver<Done>),
    lists: Lists,
    /// The command line asks for something else than a command.
    pending: Option<Pending>,
    extra: extras::Extra,
    /// This TUI's settings (opening another workspace needs them).
    cfg: Option<crate::config::Config>,
    /// The Project tab's state.
    proj: sheets::ProjectState,
}

impl App {
    fn new(t: Theme, layout: Option<String>, tab: Tab, keymap: core::keymap::Keymap, live: Option<Live>) -> App {
        let mut m = if live.is_some() { Model::empty(tab) } else { Model::demo(tab, 0.) };
        m.keymap = keymap;
        m.set_tab(tab);
        let mut d = App {
            stamp: vec![],
            lay: ui::tree::Layout::fallback(),
            t,
            layout,
            m,
            fitted: false,
            quit: false,
            dragging: false,
            panning: None,
            last_click: None,
            watched: Instant::now(),
            shape: false,
            cursor_style: None,
            blink_at: None,
            blink_from: Instant::now(),
            start: Instant::now(),
            live,
            confirm: None,
            pane_drag: None,
            lights_out: false,
            jobs: std::sync::mpsc::channel(),
            lists: Lists::default(),
            pending: None,
            extra: extras::Extra::default(),
            cfg: None,
            proj: Default::default(),
        };
        d.load_layout();
        d.stamp = d.files();
        d.warnings();
        d
    }

    /// The workspace, into the model.
    fn sync(&mut self) {
        let Some(l) = self.live.as_mut() else {
            // The preview: its sample chat can be gone into, as in the app.
            let chat = self.m.tab == Tab::Sessions && self.m.chat_on();
            let ask = self.m.tab == Tab::Diagrams && self.m.doc.is_some();
            self.m.focus = if chat {
                Focus::Chat
            } else if ask {
                Focus::Ask
            } else {
                Focus::Cosmo
            };
            if !chat && !ask {
                self.m.inside = false;
            }
            return;
        };
        l.sync(&mut self.m, &self.t);
        if l.doc_loaded {
            l.doc_loaded = false;
            self.fitted = false;
        }
        if l.editor_closed {
            l.editor_closed = false;
            if self.m.tab == Tab::Code {
                self.m.set_tab(Tab::Sessions);
            }
            self.m.say(Level::Info, self.t.text("notice.nvim_closed"));
        }
    }

    /// A key: to the program that has the keyboard (an agent, Neovim),
    /// unless it comes after the prefix; else Cosmo's.
    fn key_event(&mut self, ev: KeyEvent) {
        if ev.kind == KeyEventKind::Release {
            return;
        }
        // Typing keeps the cursor shown.
        self.blink_from = Instant::now();
        // The settings, a question, a menu or the command line, over
        // everything, take the keys while open.
        let overlay = self.m.modal.is_some() || self.m.menu.is_some() || self.m.cmdline.is_some() || self.m.settings.is_some();
        let (code, mods) = (ev.code, ev.modifiers);
        if !overlay && self.m.keymap.is("palette", code, mods) {
            // The command palette, from anywhere (as Mod+K in the app).
            self.open_palette();
            return;
        }
        if !overlay && self.m.inside && self.m.focus != Focus::Cosmo {
            if self.m.keymap.prefix.matches(code, mods) || self.m.keymap.is("leave_pane", code, mods) {
                // shift+esc and the prefix leave any pane, an agent's
                // terminal too, and never reach the program.
                self.m.leave();
                return;
            }
            if self.m.focus == Focus::Chat {
                if self.chat_key(&ev) {
                    return;
                }
            } else if self.m.focus == Focus::Ask {
                if self.ask_key(&ev) {
                    return;
                }
            } else if let Some(l) = self.live.as_mut() {
                if self.m.focus == Focus::Editor && l.editor_mode(&self.m).is_some_and(|(mode, waiting)| mode == "n" && !waiting) {
                    // Neovim's Normal mode: nobody is typing. Esc leaves; the
                    // tab keys and the quit key (it asks first) are Cosmo's.
                    let km = &self.m.keymap;
                    if km.is("leave", code, mods) {
                        self.m.leave();
                        return;
                    }
                    if (self.m.normal_tabs && (km.is("next_tab", code, mods) || km.is("prev_tab", code, mods))) || km.is("quit", code, mods) {
                        self.key(code, mods);
                        return;
                    }
                }
                if let Some(k) = core::keys::Key::from_event(&ev) {
                    l.key_to_pane(&self.m, &k);
                }
                return;
            }
        }
        self.key(code, mods);
    }

    /// Pasted text: to the program that has the keyboard, or the command line.
    fn paste(&mut self, text: &str) {
        self.blink_from = Instant::now();
        if let Some(line) = self.m.cmdline.as_mut() {
            line.push_str(&text.replace(['\n', '\r'], " "));
            return;
        }
        if self.m.modal.is_some() || self.m.menu.is_some() || self.m.settings.is_some() || !self.m.inside {
            return;
        }
        if self.m.focus == Focus::Chat {
            self.chat_paste(text);
            return;
        }
        if self.m.focus == Focus::Ask {
            self.m.ask.insert(text);
            return;
        }
        if let Some(l) = self.live.as_mut() {
            l.paste_to_pane(&self.m, text);
        }
    }

    /// Asks a question; `yes` is what answering yes does.
    fn ask(&mut self, title: String, lines: Vec<Line<'static>>, yes_no: (String, String), confirm: Confirm) {
        let (yes, no) = self.m.keymap.answers();
        self.m.modal = Some(Modal { title, lines, answers: vec![(yes, yes_no.0, true), (no, yes_no.1, false)] });
        self.confirm = Some(confirm);
    }

    /// The question was answered yes.
    fn confirmed(&mut self) {
        self.m.modal = None;
        match self.confirm.take() {
            Some(Confirm::Layoff) => self.layoff(),
            Some(Confirm::Info) | None => {}
            Some(Confirm::Trust(line)) => {
                if let Some(l) = self.live.as_mut() {
                    match l.e.trust() {
                        Ok(()) => self.command(&line),
                        Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                    }
                }
            }
            Some(Confirm::Quit) => self.quit = true,
            Some(Confirm::DeleteCrew(id)) => self.crew_delete(&id),
            Some(Confirm::ClearManifest) => {
                if let Some(l) = self.live.as_ref() {
                    let r = cosmo_core::manifest::clear(&l.e.ws.store);
                    if let Err(e) = r {
                        self.m.say(Level::Err, format!("{e:#}"));
                    }
                    self.project_refresh();
                }
            }
            Some(c) => self.confirmed_feature(c),
        }
    }

    /// The question was answered no.
    fn declined(&mut self) {
        self.m.modal = None;
        if let Some(c) = self.confirm.take() {
            self.declined_feature(&c);
        }
    }

    /// Leaving: always asked first (and said when Neovim has unsaved changes).
    fn ask_quit(&mut self) {
        let n = self.live.as_ref().map_or(0, |l| l.unsaved());
        let t = &self.t;
        let again = self.m.keymap.labels("quit").into_iter().next().unwrap_or_default();
        let dim = ratatui::style::Style::default().fg(t.c("dim").color());
        let mut lines = Vec::new();
        if n > 0 {
            lines.push(Line::from(t.text_n("quit.question", n, &|k| (k == "n").then(|| n.to_string()))));
        }
        if self.live.is_some() {
            lines.push(Line::from(t.text("quit.agents")));
        }
        lines.push(Line::styled(t.text_with("quit.again", &|k| (k == "key").then(|| again.clone())), dim));
        let (title, yes) = if n > 0 { (t.text("quit.title"), t.text("quit.yes")) } else { (t.text("quit.leave_title"), t.text("quit.leave")) };
        self.ask(title, lines, (yes, t.text("quit.no")), Confirm::Quit);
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

    fn set_theme(&mut self, mut t: Theme) {
        if self.cfg.as_ref().is_some_and(|c| !c.art) {
            t.drop_art();
        }
        if let Some(l) = self.live.as_mut() {
            l.set_theme(&t);
        }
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

    /// The next worktree in the list (the Code tab opens it).
    fn step_worktree(&mut self, by: isize) {
        let n = self.m.worktrees.len() as isize;
        if n > 0 {
            let at = self.m.sel_worktree.map_or(if by > 0 { -1 } else { 0 }, |i| i as isize);
            self.m.sel_worktree = Some((at + by).rem_euclid(n) as usize);
        }
    }

    fn step_session(&mut self, by: isize) {
        let n = self.m.sessions.len() as isize;
        if n > 0 {
            self.m.selected = (self.m.selected as isize + by).rem_euclid(n) as usize;
            self.m.sel_worktree = None;
            self.m.enter_soon = false;
        }
    }

    fn key(&mut self, code: KeyCode, mods: KeyModifiers) {
        let km = self.m.keymap.clone();
        if self.m.modal.is_some() {
            // Asked whether to leave: the quit key again leaves (ctrl+c twice).
            if km.is("question.yes", code, mods) || (matches!(self.confirm, Some(Confirm::Quit)) && km.is("quit", code, mods)) {
                self.confirmed();
            } else if km.is("question.no", code, mods) || (matches!(code, KeyCode::Esc | KeyCode::Enter) && matches!(self.confirm, Some(Confirm::Info))) {
                self.declined();
            }
            return;
        }
        if let Some(mn) = self.m.menu.as_mut()
            && let Some(q) = mn.query.as_mut()
        {
            // A searchable list: letters search; arrows, Enter and Esc work.
            match code {
                KeyCode::Char(c) if !mods.contains(KeyModifiers::CONTROL) => {
                    q.push(c);
                    mn.refilter(&self.t);
                    return;
                }
                KeyCode::Backspace => {
                    q.pop();
                    mn.refilter(&self.t);
                    return;
                }
                KeyCode::Up => return self.menu_move(-1),
                KeyCode::Down => return self.menu_move(1),
                KeyCode::PageUp => return self.menu_move(-10),
                KeyCode::PageDown => return self.menu_move(10),
                _ => {}
            }
        }
        if let Some(mn) = &self.m.menu {
            match km.action("menu", code, mods) {
                Some("close") => self.close_menu(false),
                Some("up") => self.menu_move(-1),
                Some("down") => self.menu_move(1),
                Some("pick") => self.menu_run(mn.sel),
                Some("open") if mn.tree => self.menu_open(),
                Some("fold") if mn.tree => self.menu_fold(),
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
            // The list under the line: what is picked, for the word typed.
            let word = text.split_whitespace().next().unwrap_or("").to_string();
            if self.m.complete_for != word {
                self.m.complete_for = word.clone();
                self.m.complete_sel = 0;
            }
            let listed = if text.contains(' ') || self.pending.is_some() { Vec::new() } else { core::commands::complete(&word) };
            let ctrl = mods.contains(KeyModifiers::CONTROL);
            let picked = listed.get(self.m.complete_sel.min(listed.len().saturating_sub(1))).map(|s| s.name);
            match code {
                KeyCode::Up | KeyCode::Down if !listed.is_empty() => {
                    let n = listed.len();
                    self.m.complete_sel = if code == KeyCode::Up { (self.m.complete_sel + n - 1) % n } else { (self.m.complete_sel + 1) % n };
                    return;
                }
                KeyCode::Char('p' | 'n') if ctrl && !listed.is_empty() => {
                    let n = listed.len();
                    self.m.complete_sel = if code == KeyCode::Char('p') { (self.m.complete_sel + n - 1) % n } else { (self.m.complete_sel + 1) % n };
                    return;
                }
                KeyCode::Enter if picked.is_some() && (self.m.complete_sel > 0 || !word.is_empty() && core::commands::lookup(&word).is_none() && !self.m.keymap.aliases.contains_key(&word)) => {
                    // Another one picked, or a word that is not a command: the picked one.
                    let name = picked.unwrap_or_default();
                    return self.click(Act::Complete(name.to_string()), 0, 0, false);
                }
                _ => {}
            }
            let Some(text) = self.m.cmdline.as_mut() else { return };
            match code {
                KeyCode::Esc => {
                    self.m.cmdline = None;
                    self.m.prompt = None;
                    self.m.secret = false;
                    self.pending = None;
                }
                KeyCode::Backspace if text.is_empty() && self.pending.is_none() => self.m.cmdline = None,
                KeyCode::Backspace => _ = text.pop(),
                KeyCode::Tab if self.pending.is_some() => {}
                KeyCode::Tab => {
                    if let Some(name) = picked {
                        *text = name.to_string();
                    }
                }
                // The shell's own: ctrl+u clears the line, ctrl+w the last word.
                KeyCode::Char('u') if mods.contains(KeyModifiers::CONTROL) => text.clear(),
                KeyCode::Char('w') if mods.contains(KeyModifiers::CONTROL) => {
                    let keep = text.trim_end().rfind(' ').map_or(0, |i| i + 1);
                    text.truncate(keep);
                }
                KeyCode::Char(_) if mods.contains(KeyModifiers::CONTROL) => {}
                KeyCode::Char(c) => text.push(c),
                KeyCode::Enter => {
                    let line = self.m.cmdline.take().unwrap_or_default();
                    self.m.prompt = None;
                    match self.pending.take() {
                        Some(p) => self.pending_line(p, &line),
                        None => self.command(&line),
                    }
                }
                _ => {}
            }
            return;
        }
        // Settings, over everything, take the keys while open.
        if self.m.settings.is_some() {
            if let Some(a) = km.action("sheet", code, mods) {
                self.sheet_action(a);
            } else if km.is("settings", code, mods) {
                self.m.settings = None;
            } else if km.is("quit", code, mods) {
                self.ask_quit();
            }
            return;
        }
        // The Project tab's own keys come first there.
        if self.m.tab == Tab::Project
            && let Some(a) = km.action("sheet", code, mods)
        {
            return self.sheet_action(a);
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
            "quit" => self.ask_quit(),
            "command" => self.m.cmdline = Some(String::new()),
            "help" => self.m.menu = Some(Menu::help(&self.t, &self.m.keymap.aliases)),
            "next_tab" => self.next_tab(false),
            "prev_tab" => self.next_tab(true),
            "tab1" | "tab2" | "tab3" | "tab4" | "tab5" => {
                let i = a.as_bytes()[3] as usize - b'1' as usize;
                if let Some(tab) = ui::layouts::tab_order(&self.t).get(i) {
                    self.m.set_tab(*tab);
                }
            }
            "themes" => self.m.menu = Some(Menu::themes(&self.t)),
            "settings" => self.open_settings(None),
            // The layout is a setting: Settings open at it.
            "layout" => {
                self.open_settings(Some("appearance"));
                if let Some(s) = self.m.settings.as_mut()
                    && let Some(i) = s.rows.iter().position(|r| r.id == "layout")
                {
                    s.sel = i;
                }
            }
            "tab_code" => self.m.set_tab(Tab::Code),
            // Every way to start a session, as a tree: the agents (each
            // with its model and effort), the crews, a terminal, a past one.
            "new" | "hire" if matches!(tab, Tab::Sessions | Tab::Code) || a == "hire" => self.open_launcher(),
            "code" if tab == Tab::Sessions => self.m.set_tab(Tab::Code),
            "view" if tab == Tab::Sessions => {
                // The chat or the agent's own terminal, kept per session.
                if let Some(id) = self.m.selected_session().map(|s| s.id.clone()) {
                    let chat = self.m.chat_on();
                    self.m.views.insert(id, !chat);
                    if self.live.is_none() {
                        self.m.refresh_hints();
                    }
                }
            }
            "open_file" if tab == Tab::Code => self.m.cmdline = Some("e ".into()),
            "wt_down" => self.step_worktree(1),
            "wt_up" => self.step_worktree(-1),
            "changes" => self.command("changes"),
            "inbox" => self.command("inbox"),
            // Sessions, Code: in the panel picked (h / l).
            "down" | "up" if matches!(tab, Tab::Sessions | Tab::Code) => {
                let by = if a == "down" { 1 } else { -1 };
                match self.m.panel {
                    ui::model::Panel::Worktrees => self.step_worktree(by),
                    _ => self.step_session(by),
                }
            }
            "down" | "up" if tab == Tab::Diagrams && !self.m.diagrams.is_empty() => {
                let n = self.m.diagrams.len() as isize;
                self.m.sel_diagram = (self.m.sel_diagram as isize + if a == "down" { 1 } else { -1 }).rem_euclid(n) as usize;
            }
            "panel_next" if matches!(tab, Tab::Sessions | Tab::Code) => self.m.step_panel(1),
            "panel_prev" if matches!(tab, Tab::Sessions | Tab::Code) => self.m.step_panel(-1),
            "focus" => match tab {
                Tab::Screens => self.action("open"),
                Tab::Sessions | Tab::Code if self.m.panel == ui::model::Panel::Worktrees => self.action("menu"),
                _ => {
                    if !self.m.enter() && tab == Tab::Sessions && self.m.sessions.is_empty() {
                        self.action("new");
                    }
                }
            },
            "leave" if self.m.inside => self.m.leave(),
            "menu" => self.item_menu(),
            "interrupt" if tab == Tab::Sessions => {
                if let (Some(l), Some(id)) = (self.live.as_mut(), self.m.selected_session().map(|s| s.id.clone())) {
                    l.e.orch.input(&id, b"\x1b");
                }
            }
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
            "save" => match self.live.as_mut() {
                Some(l) => {
                    l.save_doc(&mut self.m);
                    self.m.say(Level::Ok, "saved");
                }
                None => self.m.say(Level::Ok, "saved (the app writes it to the workspace)"),
            },
            "rename" => {
                let now = self.m.doc.as_ref().and_then(|d| d.picked_label());
                match now {
                    Some(label) => self.m.cmdline = Some(format!("label {label}")),
                    None => self.m.say(Level::Info, "pick a box first"),
                }
            }
            // The picked box moves; with nothing picked, the view.
            "left" if !d.nudge(-1, 0) => d.view.pan(-PAN_COLS, 0),
            "right" if !d.nudge(1, 0) => d.view.pan(PAN_COLS, 0),
            "up" if !d.nudge(0, -1) => d.view.pan(0, -PAN_ROWS),
            "down" if !d.nudge(0, 1) => d.view.pan(0, PAN_ROWS),
            "pan_left" => d.view.pan(-PAN_COLS, 0),
            "pan_right" => d.view.pan(PAN_COLS, 0),
            "pan_up" => d.view.pan(0, -PAN_ROWS),
            "pan_down" => d.view.pan(0, PAN_ROWS),
            "zoom_in" | "zoom_out" => d.view.zoom(if a == "zoom_in" { ZOOM } else { 1. / ZOOM }, c.width as i32 / 2, c.height as i32 / 2),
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

    /// The command palette (ctrl+k): over everything else.
    fn open_palette(&mut self) {
        self.m.cmdline = None;
        self.m.menu = Some(ui::palette::palette(&self.t, &self.m));
    }

    /// The picked one's menu, as a right click on it would open it: the
    /// session or worktree (by the panel), the screen, the diagram's box.
    fn item_menu(&mut self) {
        use ui::model::Panel;
        let t = &self.t;
        let m = &self.m;
        // Beside the item, where its row was drawn.
        let at = |act: Act| m.hits.rect_of(&act).map_or((m.term_area.get().x, m.term_area.get().y), |r| (r.x + 2, r.y + 1));
        let menu = match m.tab {
            Tab::Sessions | Tab::Code if m.panel == Panel::Worktrees && !m.worktrees.is_empty() => {
                let i = m.sel_worktree.unwrap_or(0);
                Some((Some(i), m.worktree_menu(t, i, at(Act::Worktree(i)))))
            }
            Tab::Sessions | Tab::Code if !m.sessions.is_empty() => Some((None, m.session_menu(t, m.selected, at(Act::Session(m.selected))))),
            Tab::Screens if !m.screens.is_empty() => Some((None, m.screen_menu(t, m.sel_screen, at(Act::Screen(m.sel_screen))))),
            Tab::Diagrams if m.doc.as_ref().is_some_and(|d| matches!(d.pick, ui::model::Pick::Node(_))) => {
                let c = m.canvas.get();
                Some((None, m.node_menu(t, (c.x + c.width / 3, c.y + c.height / 3))))
            }
            _ => None,
        };
        if let Some((wt, menu)) = menu {
            if wt.is_some() {
                self.m.sel_worktree = wt;
            }
            self.m.menu = Some(menu);
        }
    }

    /// A clicked key hint: what pressing its key does.
    fn hint(&mut self, id: &str) {
        match id {
            "prefix" | "leave" | "leave_normal" | "leave_pane" => {
                if self.m.inside {
                    self.m.leave();
                } else {
                    let p = self.m.keymap.prefix.label();
                    self.m.say(Level::Info, format!("{p} or esc leaves the chat, an agent's terminal or Neovim; enter goes in"));
                }
            }
            "panels" => self.m.step_panel(1),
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
        if let C::Ask(text) = cmd {
            return self.ask_command(text);
        }
        let cmd = match self.live_command(cmd, line) {
            Some(c) => c,
            None => return,
        };
        let cmd = match self.feature(cmd) {
            Some(c) => c,
            None => return,
        };
        let cmd = match self.extra(cmd) {
            Some(c) => c,
            None => return,
        };
        let m = &mut self.m;
        match cmd {
            C::Rename(title) => {
                if let Some(s) = m.sessions.get_mut(m.selected) {
                    s.title = title;
                }
            }
            C::Remove => {
                if m.selected < m.sessions.len() {
                    m.sessions.remove(m.selected);
                    m.selected = m.selected.min(m.sessions.len().saturating_sub(1));
                }
            }
            C::Label(text) => {
                if let Some(d) = m.doc.as_mut() {
                    d.rename(&text);
                }
            }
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
                    self.keep_theme();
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
                self.layout = Some(l.clone());
                self.load_layout();
                self.stamp = self.files();
                if self.live.is_some() {
                    self.keep_layout(l);
                }
            }
            C::Trust => m.say(Level::Ok, "trusted: agents may run here"),
            C::Help => m.menu = Some(Menu::help(&self.t, &m.keymap.aliases)),
            C::Settings => self.open_settings(None),
            C::Quit { .. } | C::LightsOut => self.quit = true,
            // The rest are features of a workspace (features.rs).
            _ => {}
        }
    }

    /// A command on the workspace; the rest (themes, layouts, menus) go on
    /// to [`App::command`]'s own.
    fn live_command(&mut self, cmd: core::commands::Command, line: &str) -> Option<core::commands::Command> {
        use core::commands::Command as C;
        let Some(l) = self.live.as_mut() else { return Some(cmd) };
        let m = &mut self.m;
        let t = &self.t;
        let sel = l.selected(m);
        let title = m.selected_session().map(|s| s.title.clone()).unwrap_or_default();
        // A plain terminal or a sign-in: fire, remove and rename are its own.
        if let Some(id) = sel.as_ref().filter(|id| l.is_shell(id) || l.is_login(id)) {
            match cmd {
                C::Fire | C::Remove => {
                    l.close_term(id);
                    m.say(Level::Ok, format!("{}: {title}", t.text("notice.closed")));
                    return None;
                }
                C::Rename(new) if l.is_shell(id) => {
                    l.shells.rename(id, Some(&new));
                    return None;
                }
                C::Rehire | C::Memo(_) | C::Handoff(_) | C::Restart | C::Model(_) | C::Access(_) => {
                    m.say(Level::Info, t.text("notice.no_session"));
                    return None;
                }
                _ => {}
            }
        }
        match cmd {
            C::Hire { agent, prompt } => {
                if !l.e.trusted() {
                    let folder = theme::user::pretty(l.e.root());
                    let lines = vec![Line::from(t.text_with("trust.question", &|k| (k == "folder").then(|| folder.clone()))), Line::from(""), Line::styled(t.text("trust.note"), ratatui::style::Style::default().fg(t.c("dim").color()))];
                    let (yes, no) = (t.text("trust.yes"), t.text("trust.no"));
                    self.ask(self.t.text("trust.title"), lines, (yes, no), Confirm::Trust(line.to_string()));
                    return None;
                }
                let cwd = l.picked_worktree(m);
                match l.hire(agent.as_deref(), &prompt, cwd) {
                    Ok(_) => {
                        m.selected = 0;
                        m.sel_worktree = None;
                        m.set_tab(Tab::Sessions);
                        // Its chat has the keys, as in the app.
                        m.enter_soon = true;
                    }
                    Err(e) => m.say(Level::Err, format!("{e:#}")),
                }
            }
            C::Fire => match sel {
                Some(id) if m.selected_session().is_some_and(|s| s.state.live()) => {
                    l.e.stop(&id);
                    m.say(Level::Ok, format!("fired: {title} (the session stays; :rehire)"));
                }
                _ => m.say(Level::Warn, "that agent is not running"),
            },
            C::Layoff => {
                if m.sessions.iter().any(|s| s.state.live()) {
                    m.modal = Some(m.layoff_modal(t));
                    self.confirm = Some(Confirm::Layoff);
                } else {
                    m.say(Level::Info, "nobody is running");
                }
            }
            C::Rehire => match sel {
                Some(id) if !m.selected_session().is_some_and(|s| s.state.live()) => {
                    if l.e.reopen(&id) {
                        m.say(Level::Ok, format!("rehired: {title}"));
                        m.set_tab(Tab::Sessions);
                    } else {
                        m.say(Level::Warn, format!("{title} cannot be brought back"));
                    }
                }
                Some(_) => m.say(Level::Info, "it is still working"),
                None => m.say(Level::Info, "no session is selected"),
            },
            C::Rename(new) => match sel {
                Some(id) => {
                    if let Err(e) = l.e.orch.rename(&id, &new) {
                        m.say(Level::Err, format!("{e:#}"));
                    }
                }
                None => m.say(Level::Info, "no session is selected"),
            },
            C::Remove => match sel {
                Some(_) if m.selected_session().is_some_and(|s| s.state.live()) => m.say(Level::Warn, "it is still running: :fire it first"),
                Some(id) => {
                    l.e.remove(&id);
                    m.say(Level::Ok, format!("removed: {title}"));
                }
                None => m.say(Level::Info, "no session is selected"),
            },
            C::Edit { file, line } => {
                m.set_tab(Tab::Code);
                if let Some(f) = file
                    && let Err(e) = l.open_file(m, &f, line)
                {
                    m.say(Level::Err, format!("{f}: {e:#}"));
                }
            }
            C::Diagram { kind, title } => {
                m.set_tab(Tab::Diagrams);
                let kind = kind.as_deref().and_then(cosmo_core::diagrams::Kind::from_id);
                match kind {
                    Some(k) => {
                        let title = if title.is_empty() { core::diagram::kinds().into_iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or_default() } else { title };
                        l.new_diagram(m, k, &title);
                    }
                    None => {
                        // Which kind: a list to pick from, then the title.
                        let items = core::diagram::kinds().into_iter().map(|(k, name, tag)| MenuItem::new(name, tag, None, Run::Type(format!("diagram {} {title}", k.id())))).collect();
                        m.menu = Some(Menu::new(t.text("menu.new_diagram"), items, None));
                    }
                }
            }
            C::Label(text) => {
                if let Some(d) = m.doc.as_mut()
                    && !d.rename(&text)
                {
                    m.say(Level::Info, "pick a box first");
                }
            }
            C::Screen(name) => match l.e.open_screen(&name) {
                Ok(_) => m.say(Level::Ok, format!("{name}: opened in your browser")),
                Err(e) => m.say(Level::Err, format!("{e:#}")),
            },
            C::Trust => match l.e.trust() {
                Ok(()) => m.say(Level::Ok, "trusted: agents may run here"),
                Err(e) => m.say(Level::Err, format!("{e:#}")),
            },
            C::Quit { force: true } => self.quit = true,
            C::Quit { force: false } => self.ask_quit(),
            C::LightsOut => {
                self.lights_out = true;
                self.ask_quit();
            }
            other => return Some(other),
        }
        None
    }

    fn layoff(&mut self) {
        self.m.modal = None;
        if let Some(l) = self.live.as_mut() {
            let n = l.e.stop_all();
            self.m.say(Level::Ok, format!("laid off {n} agents; their sessions stay"));
            return;
        }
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
        let ascii = self.t.icons == theme::Icons::Ascii;
        match run {
            // A tree's branch opens or closes; a choice in it keeps it open.
            Run::Fold => {
                if let Some(mn) = self.m.menu.as_mut() {
                    mn.sel = i;
                    let open = mn.items.get(i).and_then(|it| it.fold) == Some(false);
                    mn.set_fold(i, open, ascii);
                }
                return;
            }
            Run::Set(what) => {
                if let Some(mn) = self.m.menu.as_mut() {
                    mn.sel = i;
                }
                return self.act(&what);
            }
            _ => {}
        }
        self.close_menu(true);
        match run {
            Run::Fold | Run::Set(_) => {}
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
                    self.keep_theme();
                }
            }
            Run::Type(text) => self.m.cmdline = Some(text),
            Run::Do(what) => self.act(&what),
        }
    }

    /// In a tree: open the branch selected, or (open) go to its first node.
    fn menu_open(&mut self) {
        let ascii = self.t.icons == theme::Icons::Ascii;
        let Some(mn) = self.m.menu.as_mut() else { return };
        let i = mn.sel;
        match mn.items.get(i).and_then(|it| it.fold) {
            Some(false) => _ = mn.set_fold(i, true, ascii),
            Some(true) if mn.items.get(i + 1).is_some_and(|n| n.depth > mn.items[i].depth) => mn.sel = i + 1,
            _ => {}
        }
    }

    /// In a tree: close the branch selected, or go to the one it is in.
    fn menu_fold(&mut self) {
        let ascii = self.t.icons == theme::Icons::Ascii;
        let Some(mn) = self.m.menu.as_mut() else { return };
        let i = mn.sel;
        if mn.items.get(i).and_then(|it| it.fold) == Some(true) {
            mn.set_fold(i, false, ascii);
        } else if let Some(p) = mn.parent(i) {
            mn.sel = p;
        }
    }

    /// The canvas cell under a screen cell.
    fn canvas_at(&self, x: u16, y: u16) -> (i32, i32) {
        let c = self.m.canvas.get();
        (x as i32 - c.x as i32, y as i32 - c.y as i32)
    }

    /// The mouse over a program's pane goes to the program (an agent that
    /// asks for it, Neovim); the wheel scrolls an agent's history.
    fn pane_mouse(&mut self, ev: &MouseEvent, hit: Option<&Act>) -> bool {
        use cosmo_core::vt::{MouseAction as A, MouseButton as B};
        let Some(l) = self.live.as_mut() else { return false };
        if self.m.menu.is_some() || self.m.modal.is_some() {
            return false;
        }
        let area = if self.m.tab == Tab::Code { self.m.code_area.get() } else { self.m.term_area.get() };
        let inside = matches!(hit, Some(Act::Pane)) && area.contains(Position { x: ev.column, y: ev.row });
        let (col, row) = (ev.column.saturating_sub(area.x), ev.row.saturating_sub(area.y));
        let button = |b: MouseButton| match b {
            MouseButton::Left => B::Left,
            MouseButton::Right => B::Right,
            MouseButton::Middle => B::Middle,
        };
        match ev.kind {
            MouseEventKind::Down(b) if inside => {
                self.m.cmdline = None;
                if !self.m.inside {
                    self.m.enter();
                }
                self.pane_drag = Some(b);
                l.mouse_to_pane(&self.m, A::Press, Some(button(b)), col, row, false);
                true
            }
            MouseEventKind::Drag(b) if self.pane_drag == Some(b) => {
                l.mouse_to_pane(&self.m, A::Motion, Some(button(b)), col, row, true);
                true
            }
            MouseEventKind::Up(b) if self.pane_drag == Some(b) => {
                self.pane_drag = None;
                l.mouse_to_pane(&self.m, A::Release, Some(button(b)), col, row, false);
                true
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if inside => {
                let b = if ev.kind == MouseEventKind::ScrollUp { B::WheelUp } else { B::WheelDown };
                l.mouse_to_pane(&self.m, A::Press, Some(b), col, row, false);
                true
            }
            _ => false,
        }
    }

    fn mouse(&mut self, ev: MouseEvent) {
        let (x, y) = (ev.column, ev.row);
        self.m.hits.pointer.set(Some((x, y)));
        let hit = self.m.hits.at(x, y).map(|(_, a)| a);
        if self.pane_mouse(&ev, hit.as_ref()) {
            return;
        }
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
                    Some(Act::Worktree(i)) => {
                        self.m.sel_worktree = Some(i);
                        self.m.menu = Some(self.m.worktree_menu(&self.t, i, (x, y)));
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
            MouseEventKind::Down(MouseButton::Middle) if matches!(hit, Some(Act::Canvas)) => self.panning = Some((x, y)),
            MouseEventKind::Drag(MouseButton::Left | MouseButton::Middle) if self.panning.is_some() => {
                if let (Some((px, py)), Some(d)) = (self.panning, self.m.doc.as_mut()) {
                    // The drawing follows the pointer.
                    d.view.pan(px as i32 - x as i32, py as i32 - y as i32);
                }
                self.panning = Some((x, y));
            }
            MouseEventKind::Up(_) if self.panning.is_some() => self.panning = None,
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight if matches!(hit, Some(Act::Canvas)) => {
                if let Some(d) = self.m.doc.as_mut() {
                    d.view.pan(if ev.kind == MouseEventKind::ScrollLeft { -PAN_COLS } else { PAN_COLS }, 0);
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
                    Some(Act::Nav(_) | Act::Row(_) | Act::SheetKey(_) | Act::Sheet) if self.m.menu.is_none() => self.sheet_action(if up { "up" } else { "down" }),
                    Some(Act::Away) if self.m.settings.is_some() && self.m.menu.is_none() => {}
                    Some(Act::Item(_) | Act::Away) => self.menu_move(by),
                    Some(Act::Session(_)) if self.m.menu.is_none() => self.step_session(by),
                    Some(Act::Chat) => {
                        if let Some(c) = self.m.chat.as_mut() {
                            c.scroll_by(-by * 3);
                        }
                    }
                    Some(Act::Diagram(_)) => self.m.sel_diagram = (self.m.sel_diagram as isize + by).clamp(0, self.m.diagrams.len() as isize - 1) as usize,
                    Some(Act::Screen(_)) => self.m.sel_screen = (self.m.sel_screen as isize + by).clamp(0, self.m.screens.len() as isize - 1) as usize,
                    // As in the app: the wheel moves the view (sideways with
                    // shift), ctrl (or alt) with it zooms at the pointer.
                    Some(Act::Canvas) => {
                        let (col, row) = self.canvas_at(x, y);
                        let m = ev.modifiers;
                        if let Some(d) = self.m.doc.as_mut() {
                            if m.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
                                d.view.zoom(if up { ZOOM } else { 1. / ZOOM }, col, row);
                            } else if m.contains(KeyModifiers::SHIFT) {
                                d.view.pan(by as i32 * PAN_COLS, 0);
                            } else {
                                d.view.pan(0, by as i32 * PAN_ROWS);
                            }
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
                Act::Answer(k) if k == self.m.keymap.answers().0 => self.confirmed(),
                Act::Answer(_) => self.declined(),
                _ => {}
            }
            return;
        }
        if self.m.menu.is_some() {
            match act {
                Act::Item(i) => self.menu_run(i),
                Act::Fold(i) => {
                    let ascii = self.t.icons == theme::Icons::Ascii;
                    if let Some(mn) = self.m.menu.as_mut() {
                        mn.sel = i;
                        let open = mn.items.get(i).and_then(|it| it.fold) == Some(false);
                        mn.set_fold(i, open, ascii);
                    }
                }
                _ => self.close_menu(false),
            }
            return;
        }
        if self.m.settings.is_some() && !matches!(act, Act::Nav(_) | Act::Row(_) | Act::SheetKey(_)) {
            // A click beside Settings closes them.
            if act != Act::Sheet {
                self.m.settings = None;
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
                self.m.inside = false;
                self.m.enter_soon = false;
                self.m.panel = ui::model::Panel::Sessions;
                self.m.refresh_hints();
            }
            Act::Worktree(i) => {
                self.m.sel_worktree = Some(i);
                if double {
                    self.m.set_tab(Tab::Code);
                }
                self.m.inside = false;
                self.m.panel = ui::model::Panel::Worktrees;
                self.m.refresh_hints();
            }
            Act::Radar(i) => {
                if let Some(r) = self.m.radar.get(i).cloned() {
                    self.m.sel_worktree = self.m.worktrees.iter().position(|w| w.branch == r.a);
                    self.m.code_file = r.file.clone();
                    self.m.set_tab(Tab::Code);
                    if let Some(l) = self.live.as_mut()
                        && let Err(e) = l.open_file(&self.m, &r.file, None)
                    {
                        self.m.say(Level::Err, format!("{}: {e:#}", r.file));
                    }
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
            Act::Nav(i) => self.sheet_click(Some(i), None, double),
            Act::Row(i) => self.sheet_click(None, Some(i), double),
            Act::SheetKey(a) => self.sheet_action(a),
            Act::Run(c) => self.command(&c),
            Act::AddNode(ty) => {
                if let Some(d) = self.m.doc.as_mut() {
                    d.add_node(&ty, "New box", 4, 2);
                }
            }
            Act::Canvas => {
                // The keys are the diagram's again (out of the bar).
                if self.m.inside {
                    self.m.leave();
                }
                let (col, row) = self.canvas_at(x, y);
                if let Some(d) = self.m.doc.as_mut() {
                    if d.linking.is_none() && d.node_at(col, row).is_none() && d.edge_at(col, row).is_none() {
                        // Nothing there: nothing picked, and a drag moves the view.
                        d.pick = ui::model::Pick::None;
                        self.panning = Some((x, y));
                    } else {
                        d.press(col, row);
                        self.dragging = true;
                    }
                }
            }
            // In the app, the program in the pane gets the click.
            // A click in the chat goes into it (as Enter).
            Act::Chat => _ = self.m.enter(),
            Act::ChatModel => self.chat_pick("/model"),
            Act::ChatEffort => self.chat_pick("/effort"),
            Act::Ask => _ = self.m.enter(),
            Act::AskTarget => self.ask_target_menu(Some((x, y))),
            Act::AskSend => self.ask_send(),
            Act::Pane | Act::Answer(_) | Act::Complete(_) | Act::Item(_) | Act::Fold(_) | Act::Away | Act::Sheet => {}
        }
    }
}

/// How far a key or the wheel moves the diagram's view, and how much a
/// step zooms.
const PAN_COLS: i32 = 6;
const PAN_ROWS: i32 = 2;
const ZOOM: f32 = 1.15;

/// Why a theme could not be read, in one line: for a TOML mistake, where
/// it is and what is wrong.
pub fn reason(e: &anyhow::Error) -> String {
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
