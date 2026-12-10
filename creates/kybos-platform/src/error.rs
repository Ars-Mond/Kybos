use std::io;
use std::path::PathBuf;

/// Errors produced by operating system integration.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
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
    /// A registry key could not be read or written.
    #[error("cannot update registry key {key}: {source}")]
    Registry {
        /// Key path below the hive.
        key: String,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// A system tool failed or is missing.
    #[error("{program} failed: {message}")]
    Command {
        /// The tool that was run.
        program: String,
        /// Exit status or error message.
        message: String,
    },
    /// The home directory is unknown.
    #[error("cannot determine the home directory")]
    NoHomeDir,
    /// The running instance cannot be reached.
    #[error("cannot reach the running Kybos instance: {0}")]
    Instance(#[source] io::Error),
}

impl PlatformError {
    pub(crate) fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
