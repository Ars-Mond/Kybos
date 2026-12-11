//! Data Kybos keeps between runs that is not a setting: the update check schedules and their findings.

use kybos_core::updates::UpdateCandidate;
use kybos_core::{Library, Target, Version};
use serde::{Deserialize, Serialize};

/// A Kybos release newer than the running one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppUpdate {
    /// Version of the release.
    pub version: Version,
    /// Web page of the release, where its installers are listed.
    pub url: String,
}

/// Contents of `state.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    /// When the last update check finished, as a Unix timestamp.
    pub last_check: Option<u64>,
    /// Patch releases found by the last check that are not installed yet.
    pub updates: Vec<UpdateCandidate>,
    /// Error of the last check, if it failed.
    pub last_error: Option<String>,
    /// When the last check for a newer Kybos finished, as a Unix timestamp.
    pub last_app_check: Option<u64>,
    /// The newer Kybos release found by the last check.
    pub app_update: Option<AppUpdate>,
    /// Error of the last check for a newer Kybos, if it failed.
    pub last_app_error: Option<String>,
}

impl State {
    /// Whether an update check is due at `now` with checks every `interval` seconds.
    ///
    /// A last check in the future means the clock was turned back, so a check is due.
    pub(crate) fn check_due(&self, now: u64, interval: u64) -> bool {
        is_due(self.last_check, now, interval)
    }

    /// Whether a check for a newer Kybos is due at `now` with checks every `interval` seconds.
    pub(crate) fn app_check_due(&self, now: u64, interval: u64) -> bool {
        is_due(self.last_app_check, now, interval)
    }

    /// Forgets the found Kybos release once `running` is that version or a newer one, e.g. after the user installed it.
    pub(crate) fn forget_installed_app(&mut self, running: Version) {
        if self
            .app_update
            .as_ref()
            .is_some_and(|update| update.version <= running)
        {
            self.app_update = None;
        }
    }

    /// Drops candidates whose version, or a newer one, is now installed for `target`'s system.
    pub(crate) fn prune_installed(&mut self, library: &Library, target: Target) {
        self.updates.retain(|candidate| {
            !library.builds.iter().any(|b| {
                b.target.os == target.os
                    && b.series() == candidate.series
                    && b.version >= candidate.available
            })
        });
    }
}

/// Whether a check that last finished at `last` is due at `now` with checks every `interval` seconds.
///
/// A last check in the future means the clock was turned back, so a check is due.
fn is_due(last: Option<u64>, now: u64, interval: u64) -> bool {
    last.is_none_or(|last| last > now || now - last >= interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_is_due_after_the_interval() {
        let mut state = State::default();
        assert!(state.check_due(1_000, 3_600));
        state.last_check = Some(1_000);
        assert!(!state.check_due(2_000, 3_600));
        assert!(state.check_due(4_600, 3_600));
        assert!(state.check_due(500, 3_600), "clock turned back");
    }

    #[test]
    fn app_check_keeps_its_own_schedule() {
        let mut state = State {
            last_check: Some(1_000),
            ..State::default()
        };
        assert!(state.app_check_due(2_000, 3_600));
        state.last_app_check = Some(2_000);
        assert!(!state.app_check_due(3_000, 3_600));
        assert!(state.app_check_due(5_600, 3_600));
    }

    #[test]
    fn found_release_is_forgotten_once_it_runs() {
        let found = AppUpdate {
            version: Version::new(0, 3, 0),
            url: "https://example.org/v0.3.0".to_owned(),
        };
        let mut state = State {
            app_update: Some(found.clone()),
            ..State::default()
        };
        state.forget_installed_app(Version::new(0, 2, 0));
        assert_eq!(state.app_update, Some(found));
        state.forget_installed_app(Version::new(0, 3, 0));
        assert_eq!(state.app_update, None);
    }
}
