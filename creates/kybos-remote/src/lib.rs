//! Access to official Blender releases on download.blender.org.
//!
//! - [`ReleaseClient`] reads the release index: the list of series and the archives of each series.
//! - [`install`] downloads an archive, verifies it against the published SHA-256 list, unpacks it and registers the result as a build folder.
//!
//! Archives are unpacked with the zip reader on Windows, the system `tar` on Linux and `hdiutil` on macOS, so every platform installs its native archive type.

mod client;
mod download;
mod error;
mod extract;
pub mod index;
mod install;

pub use client::{DEFAULT_BASE_URL, ReleaseClient, parse_checksums};
pub use download::{CancelToken, Progress, Stage};
pub use error::RemoteError;
pub use install::{InstallRequest, folder_name, install};
