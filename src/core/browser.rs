//! Opening a file or a link in the default browser. Under WSL that is the
//! Windows one (Linux has none there, and `xdg-open` often is missing):
//! the path goes over as a Windows path (`wslpath -w`) to `explorer.exe`.
use anyhow::{Result, anyhow};
use std::process::{Command, Stdio};

pub fn open(target: &str) -> Result<()> {
    if wsl() {
        return open_in_windows(target);
    }
    open::that_detached(target).map_err(|e| anyhow!("could not open the browser: {e}"))
}

/// Running under WSL (its interop sets `WSL_DISTRO_NAME`).
fn wsl() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WSL_DISTRO_NAME").is_some_and(|v| !v.is_empty())
}

fn open_in_windows(target: &str) -> Result<()> {
    let link = target.contains("://");
    let arg = if link {
        target.to_string()
    } else {
        let out = Command::new("wslpath").args(["-w", target]).output().map_err(|e| anyhow!("wslpath: {e}"))?;
        if !out.status.success() {
            return Err(anyhow!("wslpath: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    // explorer.exe hands it to the default browser; it ends at once.
    Command::new("explorer.exe")
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| anyhow!("could not open the Windows browser: {e}"))
}
