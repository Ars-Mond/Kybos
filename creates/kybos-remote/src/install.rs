use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use kybos_core::library::{BuildMarker, DetectedBuild, write_marker};
use kybos_core::time::now_unix;
use kybos_core::{Artifact, BuildSource, Target, Version};

use crate::client::ReleaseClient;
use crate::download::{CancelToken, Progress, Stage, download_to};
use crate::error::RemoteError;
use crate::extract::extract;

/// Name of the hidden working folder created next to installed builds.
const WORK_DIR: &str = ".kybos-tmp";

/// What to install and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallRequest {
    /// Version of the release.
    pub version: Version,
    /// Archive to download.
    pub artifact: Artifact,
    /// Checksum list of the release, if published.
    pub checksum_url: Option<String>,
    /// Folder that receives the build folder: the shared library or any folder the user picks.
    pub parent_dir: PathBuf,
}

/// Name of the folder a build is installed into, e.g. `blender-4.2.3-windows-x64`.
#[must_use]
pub fn folder_name(version: Version, target: Target) -> String {
    format!("blender-{version}-{target}")
}

/// Removes the working folder when the installation ends, successfully or not.
struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            log::warn!("cannot remove {}: {err}", self.0.display());
        }
        // Remove the shared working folder too once no other installation uses it.
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

/// Downloads, verifies and unpacks a release, and returns the installed build.
///
/// The archive is downloaded into a hidden working folder inside [`InstallRequest::parent_dir`], so the final move is a rename on the same drive. When the release publishes a checksum list, the download must match it; if the list itself cannot be fetched, the installation continues and the problem is logged.
///
/// # Errors
///
/// - [`RemoteError::DestinationExists`] if the build folder already exists;
/// - [`RemoteError::Http`] if the download fails;
/// - [`RemoteError::ChecksumMismatch`] if the archive is damaged;
/// - [`RemoteError::Cancelled`] if `cancel` was triggered;
/// - [`RemoteError::Zip`], [`RemoteError::Tool`], [`RemoteError::UnsupportedFormat`] or [`RemoteError::NoBuildInArchive`] if unpacking fails;
/// - [`RemoteError::Io`] or [`RemoteError::Core`] for file system failures.
pub fn install(
    client: &ReleaseClient,
    request: &InstallRequest,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<DetectedBuild, RemoteError> {
    let artifact = &request.artifact;
    let name = folder_name(request.version, artifact.target);
    let final_dir = request.parent_dir.join(&name);
    if final_dir.exists() {
        return Err(RemoteError::DestinationExists(final_dir));
    }
    let work = request
        .parent_dir
        .join(WORK_DIR)
        .join(format!("{name}-{}", now_unix()));
    fs::create_dir_all(&work).map_err(|e| RemoteError::io("create directory", &work, e))?;
    let work = WorkDir(work);

    on_progress(Progress {
        stage: Stage::Preparing,
        done: 0,
        total: None,
    });
    let expected = request.checksum_url.as_deref().and_then(|url| {
        client
            .checksums(url)
            .inspect_err(|err| log::warn!("checksum list unavailable: {err}"))
            .ok()?
            .remove(&artifact.file_name)
    });
    cancel.check()?;

    let archive = work.0.join(&artifact.file_name);
    let actual = download_to(client.agent(), &artifact.url, &archive, cancel, on_progress)?;
    if let Some(expected) = expected
        && expected != actual
    {
        return Err(RemoteError::ChecksumMismatch {
            file: artifact.file_name.clone(),
            expected,
            actual,
        });
    }

    let staging = work.0.join("staging");
    fs::create_dir_all(&staging).map_err(|e| RemoteError::io("create directory", &staging, e))?;
    let root = extract(
        &archive,
        artifact.format,
        &staging,
        artifact.target.os,
        cancel,
        on_progress,
    )?;

    on_progress(Progress {
        stage: Stage::Finishing,
        done: 0,
        total: None,
    });
    let source = BuildSource::Downloaded {
        url: artifact.url.clone(),
        sha256: Some(actual),
    };
    let installed_at = now_unix();
    write_marker(
        &root,
        &BuildMarker {
            version: request.version,
            target: artifact.target,
            source: source.clone(),
            installed_at,
        },
    )?;
    rename_with_retry(&root, &final_dir)?;
    log::info!(
        "installed Blender {} into {}",
        request.version,
        final_dir.display()
    );
    Ok(DetectedBuild {
        version: request.version,
        target: artifact.target,
        path: final_dir,
        source,
        installed_at,
    })
}

/// Renames a freshly unpacked folder, retrying briefly because virus scanners on Windows hold new files open for a moment.
fn rename_with_retry(from: &Path, to: &Path) -> Result<(), RemoteError> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(_) if attempt < 10 => {
                attempt += 1;
                thread::sleep(Duration::from_millis(300));
            }
            Err(err) => return Err(RemoteError::io("move", from, err)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kybos_core::{Arch, ArchiveFormat, Os};

    #[test]
    fn folder_names_are_unique_per_target() {
        let target = Target {
            os: Os::Windows,
            arch: Arch::Arm64,
        };
        assert_eq!(
            folder_name(Version::new(5, 3, 1), target),
            "blender-5.3.1-windows-arm64"
        );
    }

    #[test]
    fn existing_destination_is_refused_before_downloading() {
        let dir = std::env::temp_dir().join(format!("kybos-install-{}", std::process::id()));
        let target = Target::host();
        let version = Version::new(4, 2, 3);
        fs::create_dir_all(dir.join(folder_name(version, target))).unwrap();
        let request = InstallRequest {
            version,
            artifact: Artifact {
                file_name: "x.zip".into(),
                url: "https://invalid.example/x.zip".into(),
                target,
                format: ArchiveFormat::Zip,
                size: None,
                published: None,
            },
            checksum_url: None,
            parent_dir: dir.clone(),
        };
        let result = install(
            &ReleaseClient::new(),
            &request,
            &CancelToken::new(),
            &mut |_| {},
        );
        assert!(matches!(result, Err(RemoteError::DestinationExists(_))));
        fs::remove_dir_all(dir).unwrap();
    }
}
