//! Platform directories of the launcher and of Blender itself.

use std::env;
use std::path::PathBuf;

use crate::error::CoreError;
use crate::version::Series;

/// Name of the application directory inside the platform locations.
const APP_DIR: &str = "Kybos";

/// Directories where the launcher keeps its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    /// Settings and the build registry.
    pub config: PathBuf,
    /// Downloaded builds (the default library) and logs.
    pub data: PathBuf,
    /// Cached release listings.
    pub cache: PathBuf,
}

impl AppDirs {
    /// Resolves the platform directories.
    ///
    /// - Windows: `%APPDATA%\Kybos` for configuration, `%LOCALAPPDATA%\Kybos` for data and cache.
    /// - macOS: `~/Library/Application Support/Kybos` and `~/Library/Caches/Kybos`.
    /// - Linux: `$XDG_CONFIG_HOME/kybos`, `$XDG_DATA_HOME/kybos` and `$XDG_CACHE_HOME/kybos`, with the usual fallbacks under `~`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NoHomeDir`] if the home directory cannot be determined.
    pub fn discover() -> Result<Self, CoreError> {
        if cfg!(target_os = "windows") {
            let roaming = env_dir("APPDATA").ok_or(CoreError::NoHomeDir)?;
            let local = env_dir("LOCALAPPDATA").unwrap_or_else(|| roaming.clone());
            Ok(Self {
                config: roaming.join(APP_DIR),
                data: local.join(APP_DIR),
                cache: local.join(APP_DIR).join("cache"),
            })
        } else if cfg!(target_os = "macos") {
            let home = home_dir().ok_or(CoreError::NoHomeDir)?;
            let support = home.join("Library/Application Support").join(APP_DIR);
            Ok(Self {
                config: support.clone(),
                data: support,
                cache: home.join("Library/Caches").join(APP_DIR),
            })
        } else {
            let home = home_dir().ok_or(CoreError::NoHomeDir)?;
            let xdg = |var: &str, fallback: &str| {
                env_dir(var)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| home.join(fallback))
                    .join("kybos")
            };
            Ok(Self {
                config: xdg("XDG_CONFIG_HOME", ".config"),
                data: xdg("XDG_DATA_HOME", ".local/share"),
                cache: xdg("XDG_CACHE_HOME", ".cache"),
            })
        }
    }

    /// Directories rooted at `root`, for tests and portable setups.
    #[must_use]
    pub fn under(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            config: root.join("config"),
            data: root.join("data"),
            cache: root.join("cache"),
        }
    }

    /// Default shared folder for downloaded builds.
    #[must_use]
    pub fn default_library(&self) -> PathBuf {
        self.data.join("builds")
    }

    /// File with user settings.
    #[must_use]
    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    /// File with the registry of installed builds.
    #[must_use]
    pub fn library_file(&self) -> PathBuf {
        self.config.join("library.json")
    }

    /// File with runtime state: the last update check and pending updates.
    #[must_use]
    pub fn state_file(&self) -> PathBuf {
        self.data.join("state.json")
    }

    /// Log file of the current session.
    #[must_use]
    pub fn log_file(&self) -> PathBuf {
        self.data.join("kybos.log")
    }
}

/// Reads a directory path from an environment variable, ignoring empty values.
fn env_dir(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The user's home directory from `USERPROFILE` on Windows or `HOME` elsewhere.
#[must_use]
pub fn home_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        env_dir("USERPROFILE")
    } else {
        env_dir("HOME")
    }
}

/// Default user resource directory of a Blender series, which holds `config/`, `scripts/`, `extensions/` and `datafiles/`.
///
/// Portable builds keep these files next to the executable instead; see [`crate::InstalledBuild::user_dir`].
#[must_use]
pub fn blender_user_dir(series: Series) -> Option<PathBuf> {
    let series = series.to_string();
    if cfg!(target_os = "windows") {
        Some(
            env_dir("APPDATA")?
                .join("Blender Foundation")
                .join("Blender")
                .join(series),
        )
    } else if cfg!(target_os = "macos") {
        Some(
            home_dir()?
                .join("Library/Application Support/Blender")
                .join(series),
        )
    } else {
        let config = env_dir("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| home_dir().map(|h| h.join(".config")))?;
        Some(config.join("blender").join(series))
    }
}

/// System-wide resource directory of a Blender series, shared by all users of the machine.
///
/// Blender looks for `scripts/` and `extensions/` here before the folder bundled with the build. Portable Linux builds have no such directory, so the result is `None` there.
#[must_use]
pub fn blender_system_dir(series: Series) -> Option<PathBuf> {
    let series = series.to_string();
    if cfg!(target_os = "windows") {
        Some(
            env_dir("ProgramData")?
                .join("Blender Foundation")
                .join("Blender")
                .join(series),
        )
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from("/Library/Application Support/Blender").join(series))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_live_in_their_directories() {
        let dirs = AppDirs::under("/tmp/kybos-test");
        assert!(dirs.settings_file().starts_with(&dirs.config));
        assert!(dirs.library_file().starts_with(&dirs.config));
        assert!(dirs.state_file().starts_with(&dirs.data));
        assert!(dirs.default_library().starts_with(&dirs.data));
    }

    #[test]
    fn blender_user_dir_ends_with_series() {
        if let Some(dir) = blender_user_dir(Series::new(4, 2)) {
            assert!(dir.ends_with("4.2"));
        }
    }
}
