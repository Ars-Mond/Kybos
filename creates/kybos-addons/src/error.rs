use std::io;
use std::path::PathBuf;

/// Errors produced while reading Blender's preferences file.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BlendError {
    /// The file cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The file is compressed; Blender writes its preferences uncompressed.
    #[error("the file is compressed")]
    Compressed,
    /// The file does not start with the `.blend` magic bytes.
    #[error("not a Blender file")]
    NotBlend,
    /// The file header uses a format this reader does not know.
    #[error("unsupported Blender file format")]
    Unsupported,
    /// The file is truncated or inconsistent.
    #[error("damaged Blender file: {0}")]
    Malformed(&'static str),
    /// The file has no `USER` block, so it holds no preferences.
    #[error("the file holds no preferences")]
    NoPreferences,
}
