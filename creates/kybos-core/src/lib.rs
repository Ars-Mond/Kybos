//! Domain model of the Kybos Blender launcher.
//!
//! The crate knows nothing about networking or user interfaces. It defines:
//!
//! - [`Version`] and [`Series`]: Blender version numbers and `major.minor` release lines;
//! - [`release`]: names of the archives published on download.blender.org and the targets they run on;
//! - [`Library`] and [`InstalledBuild`]: the registry of builds installed on this machine, wherever they live;
//! - [`Settings`] and [`LaunchOptions`]: user preferences and per-build launch parameters;
//! - [`launch`]: turning a build and its options into a running Blender process;
//! - [`ProcessMonitor`]: counting running Blender instances per build;
//! - [`updates`]: deciding which installed series have a newer patch release.

mod error;
pub mod launch;
pub mod library;
pub mod lts;
pub mod paths;
pub mod process;
pub mod release;
pub mod settings;
pub mod store;
pub mod time;
pub mod updates;
pub mod version;

pub use error::CoreError;
pub use launch::{EnvVar, GpuBackend, LaunchOptions};
pub use library::{BuildId, BuildSource, InstalledBuild, Library};
pub use paths::AppDirs;
pub use process::{ProcessMonitor, RunningInstance};
pub use release::{Arch, ArchiveFormat, Artifact, Os, Release, Target};
pub use settings::{Language, Settings, ThemePreference, UpdateSettings};
pub use version::{Series, Stage, Version};
