//! Opening folders, files and web pages with the system handlers.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::PlatformError;

/// Opens a folder in the file manager, or a file with its default program.
///
/// # Errors
///
/// Returns [`PlatformError::Command`] if the system handler cannot be started.
pub fn open_path(path: &Path) -> Result<(), PlatformError> {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    spawn_detached(program, path.as_os_str())
}

/// Opens a web page in the default browser.
///
/// # Errors
///
/// Returns [`PlatformError::Command`] if the system handler cannot be started.
pub fn open_url(url: &str) -> Result<(), PlatformError> {
    if cfg!(windows) {
        let mut cmd = Command::new("rundll32.exe");
        cmd.args(["url.dll,FileProtocolHandler", url]);
        spawn(cmd, "rundll32.exe")
    } else if cfg!(target_os = "macos") {
        spawn_detached("open", OsStr::new(url))
    } else {
        spawn_detached("xdg-open", OsStr::new(url))
    }
}

fn spawn_detached(program: &str, arg: &OsStr) -> Result<(), PlatformError> {
    let mut cmd = Command::new(program);
    cmd.arg(arg);
    spawn(cmd, program)
}

/// Starts a handler without waiting for it; a helper thread reaps it. Explorer exits with status 1 even on success, so the status is ignored.
fn spawn(mut cmd: Command, program: &str) -> Result<(), PlatformError> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| PlatformError::Command {
            program: program.to_owned(),
            message: e.to_string(),
        })?;
    let _ = std::thread::Builder::new()
        .name("reap-shell".to_owned())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}
