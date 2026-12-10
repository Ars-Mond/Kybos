use std::io;
use std::path::PathBuf;

/// Errors produced by the core crate.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// A file system operation failed.
    #[error("cannot {action} {}: {source}", path.display())]
    Io {
        /// What was being done, e.g. `"read"` or `"create directory"`.
        action: &'static str,
        /// The path the operation was applied to.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// A JSON document could not be parsed or written.
    #[error("invalid JSON in {}: {source}", path.display())]
    Json {
        /// The file that holds the document.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: serde_json::Error,
    },
    /// Neither the platform nor the environment names a home directory.
    #[error("cannot determine the home directory")]
    NoHomeDir,
    /// The build directory holds no Blender executable.
    #[error("no Blender executable in {}", .0.display())]
    ExecutableMissing(PathBuf),
    /// Launch arguments contain an opening quote without a closing one.
    #[error("launch arguments have an unclosed quote")]
    UnclosedQuote,
    /// The operating system refused to start a process.
    #[error("cannot start {}: {source}", program.display())]
    Spawn {
        /// The executable that was started.
        program: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// A directory was about to be deleted or moved but does not look like a Blender build.
    #[error("{} does not look like a Blender build", .0.display())]
    NotABuild(PathBuf),
    /// The destination of a move or install already exists.
    #[error("{} already exists", .0.display())]
    AlreadyExists(PathBuf),
    /// Process information is not available on this platform.
    #[error("process information is unavailable: {0}")]
    ProcessInfo(String),
}

impl CoreError {
    /// Wraps an I/O error together with the action and the path it concerns.
    pub(crate) fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}
