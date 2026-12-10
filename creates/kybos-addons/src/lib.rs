//! Add-on analysis for Blender builds.
//!
//! [`scan`] lists the add-ons and extensions of one build and marks which of them the user enabled:
//!
//! - legacy add-ons are Python modules with a `bl_info` dictionary in the build's `scripts/addons_core` (`scripts/addons` and `addons_contrib` before Blender 4.2), the user's `scripts/addons` and every script directory from the preferences;
//! - extensions, available since Blender 4.2, are packages with a `blender_manifest.toml` in the enabled extension repositories;
//! - the enabled modules, script directories and repositories come from `config/userpref.blend`, read by a small `.blend` reader that looks struct members up by name in the file's own struct catalogue.
//!
//! Nothing is imported or executed: metadata is read the same way Blender reads it to fill its add-on list.
//!
//! ```no_run
//! use kybos_addons::{ScanRequest, State, scan};
//! use kybos_core::Version;
//!
//! let report = scan(&ScanRequest {
//!     version: Version::new(4, 2, 3),
//!     resources_dir: "/opt/blender-4.2.3/4.2".into(),
//!     user_dir: Some("/home/me/.config/blender/4.2".into()),
//!     system_dir: None,
//! });
//! for addon in report.addons.iter().filter(|a| a.state == State::Enabled) {
//!     println!("{} {}", addon.name, addon.version.as_deref().unwrap_or("-"));
//! }
//! ```

mod bl_info;
mod blend;
mod error;
mod manifest;
mod prefs;
mod scan;
#[cfg(test)]
mod testing;

pub use scan::{Addon, Kind, Origin, PrefsState, Report, ScanRequest, State, scan};
