//! Cosmo's `cosmo` command: Claude's hooks call it (the session's start,
//! its turns, held permission requests), and agents report, ask and wait
//! through it. The core looks for it in `COSMO_CLI_DIR`, else beside the
//! running program: the desktop app's own folder, which this TUI's is not.
//! So before anything starts, find it on PATH or where the desktop app
//! installs it (or `cargo install` puts it) and point `COSMO_CLI_DIR` there.
use std::path::{Path, PathBuf};

pub const EXE: &str = if cfg!(windows) { "cosmo.exe" } else { "cosmo" };

/// The folder holding the `cosmo` CLI, if there is one.
pub fn find() -> Option<PathBuf> {
    let set = std::env::var_os("COSMO_CLI_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    candidates(set, beside, path, installs()).into_iter().find(|d| d.join(EXE).is_file())
}

/// Where to look, in order: the folder set, beside this program, PATH,
/// then the install places.
fn candidates(set: Option<PathBuf>, beside: Option<PathBuf>, path: Vec<PathBuf>, installs: Vec<PathBuf>) -> Vec<PathBuf> {
    set.into_iter().chain(beside).chain(path).chain(installs).collect()
}

/// Where the desktop app puts the CLI (beside its own executable), and
/// `cargo install`'s folder.
fn installs() -> Vec<PathBuf> {
    let mut out = vec![];
    if cfg!(target_os = "macos") {
        out.push(PathBuf::from("/Applications/Cosmo.app/Contents/MacOS"));
        if let Some(home) = dirs::home_dir() {
            out.push(home.join("Applications/Cosmo.app/Contents/MacOS"));
        }
    } else if cfg!(windows) {
        // The installer's per-user folder (%LOCALAPPDATA%\Cosmo).
        if let Some(local) = dirs::data_local_dir() {
            out.push(local.join("Cosmo"));
        }
    } else {
        // The .deb's.
        out.push(PathBuf::from("/usr/bin"));
    }
    let cargo = std::env::var_os("CARGO_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".cargo")));
    out.extend(cargo.map(|c| c.join("bin")));
    out
}

/// Point the core (and so the agents' hooks and PATH) at the CLI. Call
/// before any other thread starts: it sets an environment variable.
pub fn setup() {
    if let Some(dir) = find() {
        // SAFETY: called first thing, before this program starts threads.
        unsafe { std::env::set_var("COSMO_CLI_DIR", dir) };
    }
}

/// Whether agents can reach the CLI.
pub fn ready() -> bool {
    std::env::var_os("COSMO_CLI_DIR").map(PathBuf::from).is_some_and(|d| d.join(EXE).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder set wins, then this program's, then PATH, then installs.
    #[test]
    fn looks_where_it_is_told_first() {
        let p = |s: &str| PathBuf::from(s);
        let order = candidates(Some(p("/set")), Some(p("/beside")), vec![p("/a"), p("/b")], vec![p("/app")]);
        assert_eq!(order, [p("/set"), p("/beside"), p("/a"), p("/b"), p("/app")]);
        assert_eq!(candidates(None, None, vec![], vec![p("/app")]), [p("/app")]);
    }

    /// A folder with the CLI in it is found; one without is passed over.
    #[test]
    fn finds_the_folder_with_the_cli() {
        let dir = std::env::temp_dir().join(format!("cnt-cli-{}", std::process::id()));
        let (empty, with) = (dir.join("empty"), dir.join("with"));
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&with).unwrap();
        std::fs::write(with.join(EXE), "").unwrap();
        let found = candidates(None, Some(empty.clone()), vec![with.clone()], vec![]).into_iter().find(|d| d.join(EXE).is_file());
        assert_eq!(found, Some(with));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
