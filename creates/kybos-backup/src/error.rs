use std::io;
use std::path::PathBuf;

/// Errors produced while exporting or importing a profile.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// A file system operation failed.
    #[error("cannot {action} {}: {source}", path.display())]
    Io {
        /// What was being done.
        action: &'static str,
        /// The path the operation was applied to.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The zip container is damaged or cannot be written.
    #[error("cannot process archive {}: {source}", path.display())]
    Zip {
        /// The archive.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: zip::result::ZipError,
    },
    /// The manifest or launcher settings are not valid JSON.
    #[error("invalid {file} in the profile: {source}")]
    Json {
        /// Name of the document inside the archive.
        file: &'static str,
        /// The underlying error.
        #[source]
        source: serde_json::Error,
    },
    /// The archive is not a Kybos profile.
    #[error("{} is not a Kybos profile", .0.display())]
    NotAProfile(PathBuf),
    /// The profile was written by a newer Kybos.
    #[error("the profile uses format version {0}, which this Kybos does not support")]
    UnsupportedSchema(u32),
    /// The manifest names a path outside the user folder.
    #[error("the profile contains an unsafe path: {0}")]
    UnsafePath(String),
    /// A file is missing from the archive or does not match its checksum.
    #[error("the profile is damaged: {0}")]
    Damaged(String),
}

impl BackupError {
    pub(crate) fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
