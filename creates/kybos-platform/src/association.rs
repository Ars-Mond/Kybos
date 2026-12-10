//! Opening `.blend` files with the preferred build.
//!
//! On Windows and Linux the file type is registered for the Kybos executable itself (`kybos open <file>`), so Kybos can pick the preferred build at the moment a file is opened and apply its launch options. macOS LaunchServices only hands files to application bundles, so there the preferred build's `Blender.app` is registered directly and launch options do not apply.

use std::path::Path;

use crate::error::PlatformError;

/// Subcommand that opens files with the preferred build: `kybos open <file>...`.
pub const OPEN_COMMAND: &str = "open";

/// What `.blend` files should open with.
#[derive(Debug, Clone, Copy)]
pub struct BlendHandler<'a> {
    /// The Kybos executable.
    pub launcher: &'a Path,
    /// Executable of the preferred Blender build; supplies the file icon on Windows and the application bundle on macOS.
    pub blender: &'a Path,
}

/// State of the `.blend` association for the current user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssociationStatus {
    /// `.blend` files open through Kybos.
    Registered,
    /// Kybos is not registered.
    NotRegistered,
    /// Kybos is registered, but the user picked another program in the system's "Open with" dialog, which takes precedence. Holds that program's identifier.
    Overridden(String),
    /// The system offers no way to read the association.
    Unknown,
}

/// Registers the `.blend` file type for the current user.
///
/// # Errors
///
/// Returns [`PlatformError::Registry`] on Windows, [`PlatformError::Io`] or [`PlatformError::Command`] elsewhere, if registration fails.
pub fn register(handler: &BlendHandler<'_>) -> Result<(), PlatformError> {
    imp::register(handler)
}

/// Removes the registration made by [`register`]. Associations made by other programs are left alone.
///
/// # Errors
///
/// Same as [`register`].
pub fn unregister() -> Result<(), PlatformError> {
    imp::unregister()
}

/// Reports whether `.blend` files open through `launcher`.
#[must_use]
pub fn status(launcher: &Path) -> AssociationStatus {
    imp::status(launcher)
}

/// Command line stored in the system: `"<launcher>" open "<file>"`, with the system's file placeholder.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "Linux writes the command into a desktop entry and macOS registers the app bundle"
    )
)]
fn open_command(launcher: &Path, placeholder: &str) -> String {
    format!("\"{}\" {OPEN_COMMAND} {placeholder}", launcher.display())
}

#[cfg(windows)]
mod imp {
    use std::io::ErrorKind;
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    use super::{AssociationStatus, BlendHandler, open_command};
    use crate::error::PlatformError;

    const CLASSES: &str = r"Software\Classes";
    const PROG_ID: &str = "Kybos.BlendFile";
    const EXTENSION: &str = ".blend";
    const USER_CHOICE: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.blend\UserChoice";

    fn key_error(key: &str) -> impl Fn(std::io::Error) -> PlatformError + '_ {
        move |source| PlatformError::Registry {
            key: key.to_owned(),
            source,
        }
    }

    fn ignore_missing(result: std::io::Result<()>, key: &str) -> Result<(), PlatformError> {
        match result {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(key_error(key)(e)),
            _ => Ok(()),
        }
    }

    pub(super) fn register(handler: &BlendHandler<'_>) -> Result<(), PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let prog = format!(r"{CLASSES}\{PROG_ID}");
        let (key, _) = hkcu.create_subkey(&prog).map_err(key_error(&prog))?;
        key.set_value("", &"Blender File")
            .map_err(key_error(&prog))?;

        let icon = format!(r"{prog}\DefaultIcon");
        let (key, _) = hkcu.create_subkey(&icon).map_err(key_error(&icon))?;
        // Index 1 of blender.exe is the .blend document icon.
        key.set_value("", &format!("\"{}\",1", handler.blender.display()))
            .map_err(key_error(&icon))?;

        let command = format!(r"{prog}\shell\open\command");
        let (key, _) = hkcu.create_subkey(&command).map_err(key_error(&command))?;
        key.set_value("", &open_command(handler.launcher, "\"%1\""))
            .map_err(key_error(&command))?;

        let ext = format!(r"{CLASSES}\{EXTENSION}");
        let (key, _) = hkcu.create_subkey(&ext).map_err(key_error(&ext))?;
        key.set_value("", &PROG_ID).map_err(key_error(&ext))?;
        let progids = format!(r"{ext}\OpenWithProgids");
        let (key, _) = hkcu.create_subkey(&progids).map_err(key_error(&progids))?;
        key.set_value(PROG_ID, &"").map_err(key_error(&progids))?;

        refresh_shell();
        Ok(())
    }

    pub(super) fn unregister() -> Result<(), PlatformError> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let prog = format!(r"{CLASSES}\{PROG_ID}");
        ignore_missing(hkcu.delete_subkey_all(&prog), &prog)?;

        let ext = format!(r"{CLASSES}\{EXTENSION}");
        if let Ok(key) = hkcu.open_subkey_with_flags(&ext, winreg::enums::KEY_ALL_ACCESS) {
            if key.get_value::<String, _>("").is_ok_and(|v| v == PROG_ID) {
                ignore_missing(key.delete_value(""), &ext)?;
            }
            if let Ok(progids) =
                key.open_subkey_with_flags("OpenWithProgids", winreg::enums::KEY_ALL_ACCESS)
            {
                ignore_missing(progids.delete_value(PROG_ID), &ext)?;
            }
        }
        refresh_shell();
        Ok(())
    }

    pub(super) fn status(launcher: &Path) -> AssociationStatus {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let command = hkcu
            .open_subkey(format!(r"{CLASSES}\{PROG_ID}\shell\open\command"))
            .and_then(|k| k.get_value::<String, _>(""));
        let default = hkcu
            .open_subkey(format!(r"{CLASSES}\{EXTENSION}"))
            .and_then(|k| k.get_value::<String, _>(""));
        let ours = command.is_ok_and(|c| c == open_command(launcher, "\"%1\""))
            && default.is_ok_and(|d| d == PROG_ID);
        if !ours {
            return AssociationStatus::NotRegistered;
        }
        match hkcu
            .open_subkey(USER_CHOICE)
            .and_then(|k| k.get_value::<String, _>("ProgId"))
        {
            Ok(choice) if choice != PROG_ID => AssociationStatus::Overridden(choice),
            _ => AssociationStatus::Registered,
        }
    }

    /// Asks Explorer to reload file type icons. `ie4uinit -show` ships with Windows 10 and later; failure only delays the icon update.
    fn refresh_shell() {
        if let Err(err) = crate::text::run("ie4uinit.exe", &["-show"]) {
            log::debug!("icon cache refresh skipped: {err}");
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::{Path, PathBuf};

    use super::{AssociationStatus, BlendHandler};
    use crate::error::PlatformError;
    use crate::text::run;

    const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    const CONTENT_TYPE: &str = "org.blenderfoundation.blender.file";
    const BUNDLE_ID: &str = "org.blenderfoundation.blender";

    /// The `.app` bundle that contains `executable`.
    fn app_bundle(executable: &Path) -> Option<PathBuf> {
        executable
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .map(Path::to_owned)
    }

    pub(super) fn register(handler: &BlendHandler<'_>) -> Result<(), PlatformError> {
        let bundle = app_bundle(handler.blender).ok_or_else(|| PlatformError::Command {
            program: "lsregister".to_owned(),
            message: format!("{} is not inside an app bundle", handler.blender.display()),
        })?;
        // Every Blender release shares one bundle identifier; registering the preferred bundle last makes LaunchServices resolve the identifier to it.
        run(LSREGISTER, &["-f", &bundle.to_string_lossy()])?;
        let script = format!(
            "ObjC.import('CoreServices'); \
             $.LSSetDefaultRoleHandlerForContentType($('{CONTENT_TYPE}'), 0xFFFFFFFF, $('{BUNDLE_ID}'));"
        );
        run("osascript", &["-l", "JavaScript", "-e", &script]).map(|_| ())
    }

    pub(super) fn unregister() -> Result<(), PlatformError> {
        Ok(())
    }

    pub(super) fn status(_launcher: &Path) -> AssociationStatus {
        AssociationStatus::Unknown
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::{Path, PathBuf};

    use super::{AssociationStatus, BlendHandler, OPEN_COMMAND};
    use crate::error::PlatformError;
    use crate::text::{desktop_exec_quote, remove_file, run, write_file, xdg_dir};

    const MIME: &str = "application/x-blender";
    const DESKTOP_FILE: &str = "kybos-blend.desktop";
    const MIME_PACKAGE: &str = "kybos-blender.xml";

    fn data_home() -> Result<PathBuf, PlatformError> {
        xdg_dir("XDG_DATA_HOME", ".local/share")
    }

    pub(super) fn desktop_entry(launcher: &Path) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=Blender (Kybos)\nComment=Open with the preferred Blender build\nExec={} {OPEN_COMMAND} %F\nIcon=blender\nMimeType={MIME};\nNoDisplay=true\nTerminal=false\n",
            desktop_exec_quote(&launcher.to_string_lossy())
        )
    }

    const MIME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-blender">
    <comment>Blender scene</comment>
    <glob pattern="*.blend"/>
  </mime-type>
</mime-info>
"#;

    /// Runs a database update tool; distributions without it still work, only later.
    fn refresh(program: &str, dir: &Path) {
        if let Err(err) = run(program, &[&dir.to_string_lossy()]) {
            log::debug!("{program} skipped: {err}");
        }
    }

    pub(super) fn register(handler: &BlendHandler<'_>) -> Result<(), PlatformError> {
        let data = data_home()?;
        let applications = data.join("applications");
        let mime = data.join("mime");
        write_file(
            &applications.join(DESKTOP_FILE),
            &desktop_entry(handler.launcher),
        )?;
        write_file(&mime.join("packages").join(MIME_PACKAGE), MIME_XML)?;
        refresh("update-mime-database", &mime);
        refresh("update-desktop-database", &applications);
        run("xdg-mime", &["default", DESKTOP_FILE, MIME]).map(|_| ())
    }

    pub(super) fn unregister() -> Result<(), PlatformError> {
        let data = data_home()?;
        remove_file(&data.join("applications").join(DESKTOP_FILE))?;
        remove_file(&data.join("mime/packages").join(MIME_PACKAGE))?;
        refresh("update-mime-database", &data.join("mime"));
        refresh("update-desktop-database", &data.join("applications"));
        Ok(())
    }

    pub(super) fn status(launcher: &Path) -> AssociationStatus {
        let Ok(data) = data_home() else {
            return AssociationStatus::Unknown;
        };
        let entry = std::fs::read_to_string(data.join("applications").join(DESKTOP_FILE));
        if !entry.is_ok_and(|e| e == desktop_entry(launcher)) {
            return AssociationStatus::NotRegistered;
        }
        match run("xdg-mime", &["query", "default", MIME]) {
            Ok(default) if default.trim() == DESKTOP_FILE => AssociationStatus::Registered,
            Ok(default) if !default.trim().is_empty() => {
                AssociationStatus::Overridden(default.trim().to_owned())
            }
            Ok(_) => AssociationStatus::NotRegistered,
            Err(_) => AssociationStatus::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn open_command_quotes_the_launcher() {
        assert_eq!(
            super::open_command(Path::new("/opt/kybos"), "\"%1\""),
            "\"/opt/kybos\" open \"%1\""
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_entry_declares_the_mime_type() {
        let entry = super::imp::desktop_entry(Path::new("/opt/kybos"));
        assert!(entry.contains("Exec=\"/opt/kybos\" open %F"));
        assert!(entry.contains("MimeType=application/x-blender;"));
    }
}
