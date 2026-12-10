use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::error::RemoteError;

/// Step of an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Fetching the checksum list.
    Preparing,
    /// Downloading the archive.
    Downloading,
    /// Unpacking the archive.
    Extracting,
    /// Writing metadata and moving the build into place.
    Finishing,
}

/// Progress of an installation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Current step.
    pub stage: Stage,
    /// Units done: bytes while downloading, entries while extracting.
    pub done: u64,
    /// Total units, if known.
    pub total: Option<u64>,
}

impl Progress {
    /// Fraction done in `0.0..=1.0`, if the total is known.
    #[must_use]
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.filter(|t| *t > 0)?;
        // Lossy u64 -> f32 conversion is intended: a progress bar does not need exact byte counts.
        Some((self.done as f32 / total as f32).clamp(0.0, 1.0))
    }
}

/// Shared flag that asks a running operation to stop.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// Creates a token that is not cancelled.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Returns `true` once cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn check(&self) -> Result<(), RemoteError> {
        if self.is_cancelled() {
            Err(RemoteError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Lowercase hexadecimal form of a digest.
pub(crate) fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Downloads `url` into `dest` and returns the SHA-256 of the data.
///
/// `on_progress` receives the byte count after every chunk.
pub(crate) fn download_to(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<String, RemoteError> {
    let response = agent
        .get(url)
        .call()
        .map_err(|e| RemoteError::http(url, e))?;
    let total = response.body().content_length();
    let mut reader = response.into_body().into_reader();
    let mut file = File::create(dest).map_err(|e| RemoteError::io("create", dest, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 256 * 1024];
    let mut done = 0_u64;
    on_progress(Progress {
        stage: Stage::Downloading,
        done,
        total,
    });
    loop {
        cancel.check()?;
        let read = reader
            .read(&mut buffer)
            .map_err(|e| RemoteError::io("download", dest, e))?;
        if read == 0 {
            break;
        }
        let chunk = buffer.get(..read).unwrap_or_default();
        hasher.update(chunk);
        file.write_all(chunk)
            .map_err(|e| RemoteError::io("write", dest, e))?;
        done = done.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        on_progress(Progress {
            stage: Stage::Downloading,
            done,
            total,
        });
    }
    file.sync_all()
        .map_err(|e| RemoteError::io("write", dest, e))?;
    Ok(to_hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_fraction() {
        assert_eq!(to_hex(&[0x00, 0xab, 0x10]), "00ab10");
        let p = Progress {
            stage: Stage::Downloading,
            done: 50,
            total: Some(200),
        };
        assert_eq!(p.fraction(), Some(0.25));
        assert_eq!(Progress { total: None, ..p }.fraction(), None);
        assert_eq!(
            Progress {
                total: Some(0),
                ..p
            }
            .fraction(),
            None
        );
    }

    #[test]
    fn cancel_token() {
        let token = CancelToken::new();
        assert!(token.check().is_ok());
        token.clone().cancel();
        assert!(matches!(token.check(), Err(RemoteError::Cancelled)));
    }
}
