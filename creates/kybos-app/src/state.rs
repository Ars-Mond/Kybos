//! Data Kybos keeps between runs that is not a setting: the update check schedule and its findings.

use kybos_core::updates::UpdateCandidate;
use kybos_core::{Library, Target};
use serde::{Deserialize, Serialize};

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
}

impl State {
    /// Whether an update check is due at `now` with checks every `interval` seconds.
    ///
    /// A last check in the future means the clock was turned back, so a check is due.
    pub(crate) fn check_due(&self, now: u64, interval: u64) -> bool {
        self.last_check
            .is_none_or(|last| last > now || now - last >= interval)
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
}
