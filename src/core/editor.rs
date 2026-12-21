//! Code is read and written in Neovim: the user's own `nvim`, with their
//! config, in a terminal of the TUI. One per checkout, started when first
//! shown, so each worktree keeps its own buffers and language servers.
//! The TUI talks to it over the socket it listens on (`--listen`): open a
//! file at a line, ask whether anything is unsaved.

use super::keys::Key;
use anyhow::{Context, Result, anyhow, bail};
use cosmo_core::term::TermSession;
use cosmo_core::vt::{self, Frame, MouseAction, MouseButton};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// `nvim` on PATH (or the configured program), with its version.
pub fn find(program: &str) -> Option<(PathBuf, String)> {
    let out = Command::new(program).arg("--version").output().ok().filter(|o| o.status.success())?;
    let version = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or_default().trim().to_string();
    version.starts_with("NVIM").then(|| (PathBuf::from(program), version))
}

/// Where a new editor listens: a socket in the temp folder (a named pipe
/// on Windows), unique to this process.
fn socket_path() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let name = format!("cosmo-nerd-tui-{}-{n}", std::process::id());
    if cfg!(windows) { format!(r"\\.\pipe\{name}") } else { std::env::temp_dir().join(format!("{name}.sock")).display().to_string() }
}

/// What to start Neovim with.
#[derive(Clone, Debug)]
pub struct Start {
    pub program: PathBuf,
    /// The checkout it works in (its current directory).
    pub root: PathBuf,
    /// A file to open, and a line in it.
    pub file: Option<(PathBuf, Option<u32>)>,
    /// Without the user's config and plugins (`--clean`; tests).
    pub clean: bool,
}

pub struct Editor {
    pub root: PathBuf,
    program: PathBuf,
    socket: String,
    term: Arc<TermSession>,
    size: (u16, u16),
}

impl Editor {
    pub fn start(s: Start, cols: u16, rows: u16) -> Result<Editor> {
        let socket = socket_path();
        let mut args = vec!["--listen".to_string(), socket.clone()];
        if s.clean {
            args.push("--clean".into());
        }
        if let Some((file, line)) = &s.file {
            if let Some(l) = line {
                args.push(format!("+{l}"));
            }
            args.push("--".into());
            args.push(file.display().to_string());
        }
        let term = TermSession::spawn(&s.program.display().to_string(), &args, &s.root, &[], cols.max(2), rows.max(2)).context("could not start Neovim")?;
        Ok(Editor { root: s.root, program: s.program, socket, term, size: (cols, rows) })
    }

    /// Still running (`:qa` ends it; the TUI starts a new one when shown).
    pub fn alive(&self) -> bool {
        self.term.try_wait().is_none()
    }

    /// Its screen at `cols × rows` (resized first when that changed).
    pub fn frame(&mut self, theme: &vt::Theme, cols: u16, rows: u16) -> Frame {
        if self.size != (cols, rows) {
            self.term.resize(cols.max(2), rows.max(2));
            self.size = (cols, rows);
        }
        self.term.frame(theme)
    }

    /// Moves whenever its screen changed.
    pub fn generation(&self) -> u64 {
        self.term.generation()
    }

    pub fn key(&self, key: &Key) {
        let mods = vt::Mods { shift: key.shift, ctrl: key.ctrl, alt: key.alt, super_key: key.super_key };
        let bytes = self.term.with(|v| v.encode_key(&key.name, key.text.as_deref(), mods)).unwrap_or_default();
        if !bytes.is_empty() {
            self.term.input(&bytes);
        }
    }

    pub fn paste(&self, text: &str) {
        self.term.paste(text);
    }

    /// A mouse event at a cell of its screen (Neovim asks for the mouse
    /// unless the user turned it off).
    pub fn mouse(&self, action: MouseAction, button: Option<MouseButton>, col: u16, row: u16, held: bool) {
        let bytes = self.term.with(|v| v.encode_mouse(action, button, vt::Mods::default(), col as f32 + 0.5, row as f32 + 0.5, 1., 1., held)).unwrap_or_default();
        if !bytes.is_empty() {
            self.term.input(&bytes);
        }
    }

    /// Open `path` (at `line`) in the running editor, from whatever mode
    /// it is in.
    pub fn open(&self, path: &Path, line: Option<u32>) -> Result<()> {
        let path = path.display().to_string();
        // A Vim string in single quotes ('' is a quote), and `<` kept from
        // being read as a key name.
        let quoted = format!("'{}'", path.replace('\'', "''")).replace('<', "<lt>");
        let jump = line.map(|l| format!("+{l} ")).unwrap_or_default();
        let keys = format!("<C-\\><C-N><Cmd>execute 'edit {jump}' .. fnameescape({quoted})<CR>");
        self.remote(&["--remote-send", &keys]).map(|_| ())
    }

    /// Listed buffers with changes not written yet.
    pub fn unsaved(&self) -> Result<usize> {
        let out = self.remote(&["--remote-expr", "len(getbufinfo({'buflisted': 1, 'bufmodified': 1}))"])?;
        out.trim().parse().map_err(|_| anyhow!("Neovim answered {out:?}"))
    }

    /// Ask it to quit; it stays (and says why) when something is unsaved.
    pub fn quit(&self) -> Result<()> {
        self.remote(&["--remote-send", "<C-\\><C-N><Cmd>qa<CR>"]).map(|_| ())
    }

    /// End it now, unsaved changes and all.
    pub fn kill(&self) {
        self.term.kill();
    }

    fn remote(&self, args: &[&str]) -> Result<String> {
        // Headless: on Windows the remote client otherwise starts a screen
        // of its own, and its output is that screen's codes, not the answer.
        let out = Command::new(&self.program).args(["--headless", "--server", &self.socket]).args(args).output().context("could not reach Neovim")?;
        if !out.status.success() {
            bail!("Neovim: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if self.alive() {
            self.term.kill();
        }
        if !cfg!(windows) {
            let _ = std::fs::remove_file(&self.socket);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(e: &mut Editor, what: &str, secs: u64) -> bool {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            if e.frame(&vt::Theme::dark(), 80, 24).text_rows().iter().any(|r| r.contains(what)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn key(name: &str, text: Option<&str>) -> Key {
        Key { name: name.into(), text: text.map(str::to_string), shift: false, ctrl: false, alt: false, super_key: false }
    }

    /// The real `nvim`, when there is one: it shows a file, opens another
    /// at a line over its socket, takes keys, and reports unsaved changes.
    #[test]
    fn neovim_opens_files_takes_keys_and_knows_what_is_unsaved() {
        let Some((program, _)) = find("nvim") else {
            eprintln!("no nvim on PATH: skipped");
            return;
        };
        let dir = std::env::temp_dir().join(format!("cnt-nvim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Characters Vim reads specially in a file name (`<` is not allowed
        // in one on Windows).
        let second = if cfg!(windows) { "it's #2 [second] %.txt" } else { "it's <second> #2 %.txt" };
        let (a, b) = (dir.join("first.txt"), dir.join(second));
        std::fs::write(&a, "alpha line\n").unwrap();
        std::fs::write(&b, (1..=40).map(|i| format!("line number {i}\n")).collect::<String>()).unwrap();

        let mut e = Editor::start(Start { program, root: dir.clone(), file: Some((a.clone(), None)), clean: true }, 80, 24).unwrap();
        assert!(wait_for(&mut e, "alpha line", 10), "the first file shows");
        // The socket is up once Neovim has drawn.
        let deadline = Instant::now() + Duration::from_secs(5);
        while e.unsaved().is_err() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(e.unsaved().unwrap(), 0);

        e.open(&b, Some(30)).unwrap();
        assert!(wait_for(&mut e, "line number 30", 5), "the second file shows at its line");

        for (name, text) in [("i", Some("i")), ("x", Some("x")), ("escape", None)] {
            e.key(&key(name, text));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while e.unsaved().unwrap_or(0) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(e.unsaved().unwrap(), 1, "a typed change is unsaved");

        // A click on the screen's third row puts the cursor there.
        let top: usize = e.remote(&["--remote-expr", "line('w0')"]).unwrap().trim().parse().unwrap();
        e.mouse(MouseAction::Press, Some(MouseButton::Left), 4, 2, false);
        e.mouse(MouseAction::Release, Some(MouseButton::Left), 4, 2, false);
        let deadline = Instant::now() + Duration::from_secs(5);
        let line = || e.remote(&["--remote-expr", "line('.')"]).unwrap().trim().parse::<usize>().unwrap();
        while line() != top + 2 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(line(), top + 2, "the click moved the cursor");

        e.quit().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(e.alive(), "quitting with a change leaves it open");
        e.kill();
        drop(e);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
