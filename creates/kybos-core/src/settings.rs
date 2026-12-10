//! User preferences.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::launch::LaunchOptions;
use crate::library::BuildId;
use crate::paths::AppDirs;
use crate::version::Series;

/// Interface language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Follow the operating system.
    #[default]
    System,
    /// English.
    English,
    /// Russian.
    Russian,
}

/// Colour theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Follow the operating system.
    #[default]
    System,
    /// Light theme.
    Light,
    /// Dark theme.
    Dark,
}

/// Background update checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check for new patch releases of installed series in the background.
    pub enabled: bool,
    /// Hours between checks.
    pub interval_hours: u32,
    /// Download and install new patch releases of LTS series without asking.
    pub auto_install_lts: bool,
    /// After an automatic LTS update, delete the build it replaces.
    pub remove_replaced_lts: bool,
}

impl UpdateSettings {
    /// Smallest allowed interval between checks.
    pub const MIN_INTERVAL_HOURS: u32 = 1;
    /// Largest allowed interval between checks: one week.
    pub const MAX_INTERVAL_HOURS: u32 = 168;

    /// The check interval in seconds, clamped to the allowed range.
    #[must_use]
    pub fn interval_secs(&self) -> u64 {
        u64::from(
            self.interval_hours
                .clamp(Self::MIN_INTERVAL_HOURS, Self::MAX_INTERVAL_HOURS),
        ) * 3600
    }
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_hours: 24,
            auto_install_lts: true,
            remove_replaced_lts: false,
        }
    }
}

/// All user preferences, stored in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Shared folder for downloaded builds; `None` uses [`AppDirs::default_library`].
    pub library_dir: Option<PathBuf>,
    /// Interface language.
    pub language: Language,
    /// Colour theme.
    pub theme: ThemePreference,
    /// Start Kybos in the tray when the user signs in.
    pub autostart: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Background update checks.
    pub updates: UpdateSettings,
    /// List releases older than 2.80 in the catalog.
    pub show_legacy_releases: bool,
    /// Series the user treats as LTS in addition to the detected ones.
    pub extra_lts: Vec<Series>,
    /// Launch options of builds that have none of their own.
    pub default_launch: LaunchOptions,
    /// Build that opens `.blend` files.
    pub preferred_build: Option<BuildId>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            library_dir: None,
            language: Language::System,
            theme: ThemePreference::System,
            autostart: false,
            close_to_tray: true,
            updates: UpdateSettings::default(),
            show_legacy_releases: false,
            extra_lts: Vec::new(),
            default_launch: LaunchOptions::default(),
            preferred_build: None,
        }
    }
}

impl Settings {
    /// The shared library folder in effect.
    #[must_use]
    pub fn library_dir(&self, dirs: &AppDirs) -> PathBuf {
        self.library_dir
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| dirs.default_library())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"autostart": true}"#).unwrap();
        assert!(settings.autostart);
        assert!(settings.close_to_tray);
        assert_eq!(settings.updates.interval_hours, 24);
    }

    #[test]
    fn interval_is_clamped() {
        let mut updates = UpdateSettings {
            interval_hours: 0,
            ..UpdateSettings::default()
        };
        assert_eq!(updates.interval_secs(), 3600);
        updates.interval_hours = 10_000;
        assert_eq!(updates.interval_secs(), 168 * 3600);
    }

    #[test]
    fn library_dir_falls_back_to_default() {
        let dirs = AppDirs::under("/x");
        let mut settings = Settings::default();
        assert_eq!(settings.library_dir(&dirs), dirs.default_library());
        settings.library_dir = Some(PathBuf::from("/builds"));
        assert_eq!(settings.library_dir(&dirs), PathBuf::from("/builds"));
    }
}
