use std::io;
use std::path::PathBuf;

use kybos_core::{ArchiveFormat, CoreError};

/// Errors produced while reading the release index or installing a build.
#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    /// An HTTP request failed or returned an error status.
    #[error("request to {url} failed: {source}")]
    Http {
        /// The requested URL.
        url: String,
        /// The underlying error.
        #[source]
        source: ureq::Error,
    },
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
    /// A zip archive is damaged.
    #[error("cannot read archive {}: {source}", path.display())]
    Zip {
        /// The archive.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: zip::result::ZipError,
    },
    /// The downloaded file does not match the published checksum.
    #[error("{file} is damaged: expected SHA-256 {expected}, got {actual}")]
    ChecksumMismatch {
        /// File name of the archive.
        file: String,
        /// Published checksum.
        expected: String,
        /// Checksum of the downloaded file.
        actual: String,
    },
    /// A server answered with a document that does not hold what was asked for.
    #[error("unexpected answer from {url}: {message}")]
    Response {
        /// The requested URL.
        url: String,
        /// What is wrong with the answer.
        message: String,
    },
    /// The user cancelled the operation.
    #[error("cancelled")]
    Cancelled,
    /// An external unpacking tool failed.
    #[error("{tool} failed: {message}")]
    Tool {
        /// The tool, e.g. `tar` or `hdiutil`.
        tool: &'static str,
        /// Exit status and error output.
        message: String,
    },
    /// The archive type cannot be unpacked on this operating system.
    #[error("{0:?} archives cannot be installed on this system")]
    UnsupportedFormat(ArchiveFormat),
    /// The unpacked archive holds no Blender build.
    #[error("the archive does not contain a Blender build")]
    NoBuildInArchive,
    /// The destination folder is already taken.
    #[error("{} already exists", .0.display())]
    DestinationExists(PathBuf),
    /// Writing build metadata failed.
    #[error(transparent)]
    Core(#[from] CoreError),
}

impl RemoteError {
    pub(crate) fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }

    pub(crate) fn http(url: &str, source: ureq::Error) -> Self {
        Self::Http {
            url: url.to_owned(),
            source,
        }
    }
}
