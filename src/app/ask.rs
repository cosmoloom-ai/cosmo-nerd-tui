//! Asking an agent to change the open diagram, as in the Cosmo app: from
//! the bar at the foot of the canvas (or `:ask`), to the default agent at
//! once (a quick change: the drawing comes back and lands as one undo
//! step), to a new session, or to a session that runs. A session edits the
//! file; the canvas reads it again when it changes.

use super::App;
use crate::ui::ask::Target;
use crate::ui::model::{Level, Menu, MenuItem, Pick, Run};
use cosmo_core::diagrams::{self, Diagram, layout};
use cosmo_core::manifest::platform;
use cosmo_core::{pipeline, providers};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// A key while the bar has the keyboard. False: not the bar's (Cosmo's).
    pub(super) fn ask_key(&mut self, ev: &KeyEvent) -> bool {
        let (code, mods) = (ev.code, ev.modifiers);
        let km = &self.m.keymap;
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        let alt = mods.contains(KeyModifiers::ALT);
        let typed = matches!(code, KeyCode::Char(_)) && !ctrl && !alt;
        if !typed && km.is("quit", code, mods) {
            return false;
        }
        let act = km.action("ask", code, mods);
        let a = &mut self.m.ask;
        match (act, code) {
            (Some("send"), _) => self.ask_send(),
            (Some("target"), _) => self.ask_cycle(false),
            (Some("target_back"), _) => self.ask_cycle(true),
            _ if km.is("leave", code, mods) => self.m.leave(),
            (_, KeyCode::Char('a')) if ctrl => a.home(false),
            (_, KeyCode::Char('e')) if ctrl => a.home(true),
            (_, KeyCode::Char('w')) if ctrl => a.delete_word(),
            (_, KeyCode::Char('u')) if ctrl => a.delete_line(),
            (_, KeyCode::Backspace) if ctrl || alt => a.delete_word(),
            (_, KeyCode::Char(ch)) if !ctrl && !alt => a.insert(&ch.to_string()),
            (_, KeyCode::Backspace) => a.backspace(),
            (_, KeyCode::Delete) => a.delete(),
            (_, KeyCode::Left) => a.left(),
            (_, KeyCode::Right) => a.right(),
            (_, KeyCode::Home) => a.home(false),
            (_, KeyCode::End) => a.home(true),
            _ => {}
        }
        true
    }

    /// Where it can go: a quick change, a new session, each session that
    /// runs.
    fn ask_targets(&self) -> Vec<Target> {
        let mut v = vec![Target::Quick, Target::NewTask];
        v.extend(self.m.sessions.iter().filter(|s| s.state.live()).map(|s| Target::Run(s.id.clone())));
        v
    }

    /// The next place it goes (`back`: the one before).
    pub(super) fn ask_cycle(&mut self, back: bool) {
        let all = self.ask_targets();
        let at = all.iter().position(|t| *t == self.m.ask.target).unwrap_or(0) as isize;
        let next = (at + if back { -1 } else { 1 }).rem_euclid(all.len() as isize) as usize;
        self.m.ask.target = all[next].clone();
    }

    /// A list of where it can go, at `at` (where the click was).
    pub(super) fn ask_target_menu(&mut self, at: Option<(u16, u16)>) {
        let t = &self.t;
        let agent = self.m.ask_agent.clone();
        let items = self
            .ask_targets()
            .into_iter()
            .map(|target| {
                let (label, detail) = match &target {
                    Target::Quick => (t.text_with("ask.quick", &|k| (k == "agent").then(|| agent.clone())), t.text("ask.quick_about")),
                    Target::NewTask => (t.text("ask.new"), t.text("ask.new_about")),
                    Target::Run(id) => {
                        let s = self.m.sessions.iter().find(|s| s.id == *id);
                        (s.map(|s| s.title.clone()).unwrap_or_else(|| id.clone()), s.map(|s| s.agent.clone()).unwrap_or_default())
                    }
                };
                let label = if target == self.m.ask.target { format!("{label}  {}", t.glyph("ok")) } else { label };
                MenuItem::new(label, detail, None, Run::Do(format!("ask-to {}", target.key())))
            })
            .collect();
        self.m.menu = Some(Menu::new(t.text("ask.to"), items, at));
    }

    /// `ask-to <target>` (from that list): it goes there from now on.
    pub(super) fn ask_to(&mut self, key: &str) {
        if let Some(t) = Target::from_key(key) {
            self.m.ask.target = t;
        }
    }

    /// `:ask [text]`: sends it; without text, goes into the bar.
    pub(super) fn ask_command(&mut self, text: String) {
        if self.m.doc.is_none() {
            return self.m.say(Level::Info, self.t.text("ask.no_diagram"));
        }
        self.m.set_tab(crate::ui::model::Tab::Diagrams);
        if text.trim().is_empty() {
            self.m.enter();
            return;
        }
        self.m.ask.text = text;
        self.m.ask.home(true);
        self.ask_send();
    }

    /// What is written, to where the bar sends.
    pub(super) fn ask_send(&mut self) {
        let request = self.m.ask.text.trim().to_string();
        if request.is_empty() || self.m.doc.is_none() {
            return;
        }
        if self.live.is_none() {
            return self.m.say(Level::Info, self.t.text("settings.preview"));
        }
        if self.m.ask.busy.is_some() {
            return self.m.say(Level::Info, self.t.text("ask.busy"));
        }
        match self.m.ask.target.clone() {
            Target::Quick => self.ask_quick(request),
            Target::NewTask => {
                let Some(prompt) = self.ask_prompt(&request) else { return };
                let Some(l) = self.live.as_mut() else { return };
                // In the checkout the diagram is in (not a worktree of its own).
                let root = l.e.root().to_path_buf();
                match l.hire(None, &prompt, Some(root)) {
                    Ok(_) => {
                        self.m.ask.take();
                        self.m.say(Level::Ok, self.t.text("ask.started"));
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
            Target::Run(id) => {
                let Some(prompt) = self.ask_prompt(&request) else { return };
                let title = self.m.sessions.iter().find(|s| s.id == id).map(|s| s.title.clone()).unwrap_or_else(|| id.clone());
                let Some(l) = self.live.as_mut() else { return };
                match l.e.send(&id, &prompt) {
                    Ok(()) => {
                        self.m.ask.take();
                        self.m.say(Level::Ok, self.text_n("ask.sent", &[("title", title)]));
                    }
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
        }
    }

    /// What a session gets: the file to change (saved first, so it is the
    /// drawing on screen), what to change, and the rules of the format.
    fn ask_prompt(&mut self, request: &str) -> Option<String> {
        let l = self.live.as_mut()?;
        l.save_doc(&mut self.m);
        let l = self.live.as_ref()?;
        let doc = self.m.doc.as_ref()?;
        let key = doc.key.clone()?;
        let root = l.e.root().to_path_buf();
        let path = diagrams::path_of(&l.e.ws.store, &key).ok()?;
        let path = path.strip_prefix(&root).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string());
        let focus = match &doc.pick {
            Pick::Node(id) => doc.d.node(id).map(|n| format!("\nFocus on the selected elements: {} ({}).", n.id, n.label)),
            Pick::Edge(id) => doc.d.edge(id).map(|e| format!("\nFocus on the selected elements: {} ({} → {}).", e.id, e.source, e.target)),
            Pick::None => None,
        }
        .unwrap_or_default();
        let kind = doc.kind();
        let (nodes, edges) = kind.rules();
        Some(format!(
            "Revise the {} diagram in `{path}` (workspace {}).{focus}\n\nRequest: {request}\n\n\
The file is a Cosmo diagram (format v1: nodes with id, type, label, description, data, optional position; edges with id, source, target, type, label, data). \
Edit it in place: keep every id and every existing position, change only what the request asks, add new nodes without a position. \
Allowed node types: {}. Allowed edge types: {}.",
            cosmo_core::i18n::t(&kind.key()),
            root.display(),
            nodes.join(", "),
            edges.join(", ")
        ))
    }

    /// The default agent changes the drawing at once (no session); it
    /// comes back as one undo step. Kept on the Manifest's platform; a
    /// warning says where it strayed.
    fn ask_quick(&mut self, request: String) {
        let Some(doc) = self.m.doc.as_ref() else { return };
        let (d, kind, key) = (doc.d.clone(), doc.kind(), doc.key.clone());
        let focus = match &doc.pick {
            Pick::Node(id) | Pick::Edge(id) => format!(" (only the elements {id})"),
            Pick::None => String::new(),
        };
        let Some((w, s)) = self.agent_ready() else { return };
        self.m.ask.take();
        self.m.ask.busy = Some((s.kind.label().to_string(), self.m.secs));
        self.background(
            move || -> Result<(Diagram, Option<String>), String> {
                let context = pipeline::design_context(&w.store);
                let prompt = diagrams::prompt(kind, &format!("{request}{focus}"), &context, Some(&d));
                let reply = providers::complete(&s, "default", &prompt, &w.root).map_err(|e| format!("{e:#}"))?;
                let mut d = diagrams::parse_reply(&reply, kind).map_err(|e| format!("{e:#}"))?;
                let platforms = platform::platforms(&w.store);
                let warning = platform::fit_diagram(&mut d, &platforms, None).warning(&platforms);
                Ok((layout::place_missing(&d), warning))
            },
            move |app, r| {
                app.m.ask.busy = None;
                match r {
                    Ok((d, warning)) => {
                        app.ask_landed(key, d);
                        if let Some(w) = warning {
                            app.m.say(Level::Warn, w);
                        }
                    }
                    Err(e) => app.m.say(Level::Err, e),
                }
            },
        );
    }

    /// A quick change back: on the canvas when its diagram is still open
    /// (undo takes it back), else into its file.
    fn ask_landed(&mut self, key: Option<String>, d: Diagram) {
        let title = d.title.clone();
        match self.m.doc.as_mut() {
            Some(doc) if doc.key == key => {
                doc.replace(d, false);
                self.m.say(Level::Ok, self.t.text("ask.revised"));
            }
            _ => {
                let saved = match (self.live.as_ref(), key) {
                    (Some(l), Some(k)) => l.e.save_diagram(&k, &d).map(|_| ()),
                    _ => Err(anyhow::anyhow!("the diagram is gone")),
                };
                match saved {
                    Ok(()) => self.m.say(Level::Ok, self.text_n("ask.revised_other", &[("title", title)])),
                    Err(e) => self.m.say(Level::Err, format!("{e:#}")),
                }
            }
        }
    }
}
