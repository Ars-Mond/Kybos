//! Starting Kybos when the user signs in.
//!
//! - Windows: a value named `Kybos` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! - macOS: a LaunchAgent at `~/Library/LaunchAgents/app.kybos.launcher.plist`.
//! - Linux: a desktop entry at `$XDG_CONFIG_HOME/autostart/kybos.desktop`.
//!
//! The registered command passes [`BACKGROUND_ARG`] so Kybos starts hidden in the tray.

use std::path::Path;

use crate::error::PlatformError;

/// Command line flag that starts Kybos without showing its window.
pub const BACKGROUND_ARG: &str = "--background";

/// Enables or disables starting `executable` at sign-in.
///
/// # Errors
///
/// Returns [`PlatformError::Registry`] on Windows, or [`PlatformError::Io`] / [`PlatformError::NoHomeDir`] elsewhere, if the entry cannot be written or removed.
pub fn set_enabled(enabled: bool, executable: &Path) -> Result<(), PlatformError> {
    imp::set_enabled(enabled, executable)
}

/// Returns `true` if an autostart entry exists.
#[must_use]
pub fn is_enabled() -> bool {
    imp::is_enabled()
}

#[cfg(windows)]
mod imp {
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    use super::BACKGROUND_ARG;
    use crate::error::PlatformError;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Kybos";

    fn registry_error(source: std::io::Error) -> PlatformError {
        PlatformError::Registry {
            key: RUN_KEY.to_owned(),
            source,
        }
    }

    pub(super) fn set_enabled(enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = hkcu.create_subkey(RUN_KEY).map_err(registry_error)?;
        if enabled {
            let command = format!("\"{}\" {BACKGROUND_ARG}", executable.display());
            run.set_value(VALUE, &command).map_err(registry_error)
        } else {
            match run.delete_value(VALUE) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(registry_error(e)),
                _ => Ok(()),
            }
        }
    }

    pub(super) fn is_enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|run| run.get_value::<String, _>(VALUE))
            .is_ok()
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::{Path, PathBuf};

    use super::BACKGROUND_ARG;
    use crate::error::PlatformError;
    use crate::text::{home_dir, remove_file, write_file, xml_escape};

    const LABEL: &str = "app.kybos.launcher";

    fn plist_path() -> Result<PathBuf, PlatformError> {
        Ok(home_dir()?
            .join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist")))
    }

    pub(super) fn plist(executable: &Path) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>{BACKGROUND_ARG}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#,
            xml_escape(&executable.to_string_lossy())
        )
    }

    pub(super) fn set_enabled(enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        let path = plist_path()?;
        if enabled {
            write_file(&path, &plist(executable))
        } else {
            remove_file(&path)
        }
    }

    pub(super) fn is_enabled() -> bool {
        plist_path().is_ok_and(|p| p.is_file())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::{Path, PathBuf};

    use super::BACKGROUND_ARG;
    use crate::error::PlatformError;
    use crate::text::{desktop_exec_quote, remove_file, write_file, xdg_dir};

    fn entry_path() -> Result<PathBuf, PlatformError> {
        Ok(xdg_dir("XDG_CONFIG_HOME", ".config")?.join("autostart/kybos.desktop"))
    }

    pub(super) fn desktop_entry(executable: &Path) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=Kybos\nComment=Blender launcher\nExec={} {BACKGROUND_ARG}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            desktop_exec_quote(&executable.to_string_lossy())
        )
    }

    pub(super) fn set_enabled(enabled: bool, executable: &Path) -> Result<(), PlatformError> {
        let path = entry_path()?;
        if enabled {
            write_file(&path, &desktop_entry(executable))
        } else {
            remove_file(&path)
        }
    }

    pub(super) fn is_enabled() -> bool {
        entry_path().is_ok_and(|p| p.is_file())
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn plist_escapes_paths() {
        let plist = super::imp::plist(std::path::Path::new("/Apps/K&B/kybos"));
        assert!(plist.contains("<string>/Apps/K&amp;B/kybos</string>"));
        assert!(plist.contains("--background"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_entry_quotes_paths() {
        let entry = super::imp::desktop_entry(std::path::Path::new("/opt/my apps/kybos"));
        assert!(entry.contains("Exec=\"/opt/my apps/kybos\" --background"));
    }
}
