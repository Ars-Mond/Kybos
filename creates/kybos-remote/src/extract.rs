//! Unpacking of downloaded archives.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kybos_core::library::executable_path;
use kybos_core::{ArchiveFormat, Os};

use crate::download::{CancelToken, Progress, Stage};
use crate::error::RemoteError;

/// Unpacks `archive` into the empty folder `staging` and returns the root folder of the build inside it.
pub(crate) fn extract(
    archive: &Path,
    format: ArchiveFormat,
    staging: &Path,
    os: Os,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, RemoteError> {
    on_progress(Progress {
        stage: Stage::Extracting,
        done: 0,
        total: None,
    });
    match format {
        ArchiveFormat::Zip => extract_zip(archive, staging, cancel, on_progress)?,
        ArchiveFormat::TarXz | ArchiveFormat::TarBz2 => {
            if cfg!(windows) {
                return Err(RemoteError::UnsupportedFormat(format));
            }
            run_tool(
                "tar",
                &[
                    OsStr::new("-xf"),
                    archive.as_os_str(),
                    OsStr::new("-C"),
                    staging.as_os_str(),
                ],
            )?;
        }
        ArchiveFormat::Dmg => {
            if !cfg!(target_os = "macos") {
                return Err(RemoteError::UnsupportedFormat(format));
            }
            extract_dmg(archive, staging)?;
        }
    }
    find_build_root(staging, os).ok_or(RemoteError::NoBuildInArchive)
}

fn extract_zip(
    archive: &Path,
    staging: &Path,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<(), RemoteError> {
    let zip_error = |source| RemoteError::Zip {
        path: archive.to_owned(),
        source,
    };
    let file = File::open(archive).map_err(|e| RemoteError::io("open", archive, e))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(zip_error)?;
    let count = zip.len();
    let total = u64::try_from(count).ok();
    for index in 0..count {
        cancel.check()?;
        let mut entry = zip.by_index(index).map_err(zip_error)?;
        let Some(relative) = entry.enclosed_name() else {
            log::warn!("skipping unsafe archive path in {}", archive.display());
            continue;
        };
        let out = staging.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| RemoteError::io("create directory", &out, e))?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| RemoteError::io("create directory", parent, e))?;
            }
            let mut target = File::create(&out).map_err(|e| RemoteError::io("create", &out, e))?;
            io::copy(&mut entry, &mut target).map_err(|e| RemoteError::io("unpack", &out, e))?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o7777))
                    .map_err(|e| RemoteError::io("set permissions on", &out, e))?;
            }
        }
        if index % 64 == 0 || index + 1 == count {
            on_progress(Progress {
                stage: Stage::Extracting,
                done: u64::try_from(index + 1).unwrap_or(u64::MAX),
                total,
            });
        }
    }
    Ok(())
}

/// Mounts a disk image, copies `Blender.app` into `staging/build`, and unmounts the image even if copying fails.
fn extract_dmg(archive: &Path, staging: &Path) -> Result<(), RemoteError> {
    let mount = staging.join(".mount");
    fs::create_dir_all(&mount).map_err(|e| RemoteError::io("create directory", &mount, e))?;
    run_tool(
        "hdiutil",
        &[
            OsStr::new("attach"),
            OsStr::new("-nobrowse"),
            OsStr::new("-readonly"),
            OsStr::new("-noautoopen"),
            OsStr::new("-mountpoint"),
            mount.as_os_str(),
            archive.as_os_str(),
        ],
    )?;
    let copied = copy_app_bundle(&mount, &staging.join("build"));
    if let Err(err) = run_tool(
        "hdiutil",
        &[
            OsStr::new("detach"),
            mount.as_os_str(),
            OsStr::new("-force"),
        ],
    ) {
        log::warn!("cannot unmount {}: {err}", mount.display());
    }
    copied?;
    let _ = fs::remove_dir(&mount);
    Ok(())
}

fn copy_app_bundle(mount: &Path, build_root: &Path) -> Result<(), RemoteError> {
    let app = fs::read_dir(mount)
        .map_err(|e| RemoteError::io("read", mount, e))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or(RemoteError::NoBuildInArchive)?;
    fs::create_dir_all(build_root)
        .map_err(|e| RemoteError::io("create directory", build_root, e))?;
    let dest = build_root.join("Blender.app");
    run_tool("ditto", &[app.as_os_str(), dest.as_os_str()])
}

/// Returns `staging` or its only build subfolder, whichever holds the executable.
fn find_build_root(staging: &Path, os: Os) -> Option<PathBuf> {
    if executable_path(staging, os).is_file() {
        return Some(staging.to_owned());
    }
    fs::read_dir(staging)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.is_dir() && executable_path(p, os).is_file())
}

/// Runs an external tool and turns a failure into [`RemoteError::Tool`] with its error output.
fn run_tool(tool: &'static str, args: &[&OsStr]) -> Result<(), RemoteError> {
    let output = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| RemoteError::Tool {
            tool,
            message: e.to_string(),
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(RemoteError::Tool {
            tool,
            message: format!(
                "{}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kybos-extract-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn exe_name() -> &'static str {
        match Os::host() {
            Os::Windows => "blender.exe",
            Os::MacOs => "Blender.app/Contents/MacOS/Blender",
            Os::Linux => "blender",
        }
    }

    #[test]
    fn unpacks_zip_and_finds_root() {
        let dir = temp_dir("zip");
        let archive = dir.join("build.zip");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        let options = SimpleFileOptions::default();
        writer
            .start_file(format!("blender-4.2.3-x/{}", exe_name()), options)
            .unwrap();
        writer.write_all(b"binary").unwrap();
        writer
            .start_file("blender-4.2.3-x/4.2/readme.txt", options)
            .unwrap();
        writer.write_all(b"text").unwrap();
        writer.start_file("../escape.txt", options).unwrap();
        writer.write_all(b"evil").unwrap();
        writer.finish().unwrap();

        let staging = dir.join("staging");
        fs::create_dir_all(&staging).unwrap();
        let mut events = Vec::new();
        let root = extract(
            &archive,
            ArchiveFormat::Zip,
            &staging,
            Os::host(),
            &CancelToken::new(),
            &mut |p| events.push(p),
        )
        .unwrap();
        assert_eq!(root, staging.join("blender-4.2.3-x"));
        assert!(root.join("4.2/readme.txt").is_file());
        assert!(!dir.join("escape.txt").exists());
        assert!(events.iter().any(|p| p.total == Some(3)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancelled_zip_stops() {
        let dir = temp_dir("cancel");
        let archive = dir.join("build.zip");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("a.txt", SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
        let token = CancelToken::new();
        token.cancel();
        let result = extract(
            &archive,
            ArchiveFormat::Zip,
            &dir,
            Os::host(),
            &token,
            &mut |_| {},
        );
        assert!(matches!(result, Err(RemoteError::Cancelled)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn archive_without_build_is_rejected() {
        let dir = temp_dir("empty");
        let archive = dir.join("build.zip");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("docs/readme.txt", SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
        let staging = dir.join("staging");
        fs::create_dir_all(&staging).unwrap();
        let result = extract(
            &archive,
            ArchiveFormat::Zip,
            &staging,
            Os::host(),
            &CancelToken::new(),
            &mut |_| {},
        );
        assert!(matches!(result, Err(RemoteError::NoBuildInArchive)));
        fs::remove_dir_all(dir).unwrap();
    }
}
