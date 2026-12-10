//! Registry of Blender builds installed on this machine.
//!
//! Builds may live anywhere: in the shared library folder, or each in its own folder on any drive. The registry ([`Library`]) remembers where each one is. Every build installed by Kybos also carries a marker file ([`MARKER_FILE`]) so that a library folder can be rescanned after the registry is lost.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::launch::LaunchOptions;
use crate::paths::blender_user_dir;
use crate::release::{Os, Target};
use crate::time::now_unix;
use crate::version::{Series, Version};

/// Name of the metadata file Kybos writes into every build it installs.
pub const MARKER_FILE: &str = "kybos-build.json";

/// Stable identifier of an installed build, e.g. `4.2.3-windows-x64`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BuildId(pub String);

impl fmt::Display for BuildId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a build came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BuildSource {
    /// Downloaded and installed by Kybos.
    Downloaded {
        /// URL of the archive.
        url: String,
        /// SHA-256 of the archive, if it was verified.
        sha256: Option<String>,
    },
    /// An existing folder the user added.
    Imported,
}

/// A Blender build registered in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledBuild {
    /// Identifier, unique within the library.
    pub id: BuildId,
    /// Blender version.
    pub version: Version,
    /// Platform the build was made for.
    pub target: Target,
    /// Root folder of the build: the folder that holds the executable, or the folder that holds `Blender.app` on macOS.
    pub path: PathBuf,
    /// Custom name shown instead of the version.
    #[serde(default)]
    pub label: Option<String>,
    /// Shown in the tray's favourites section.
    #[serde(default)]
    pub favorite: bool,
    /// Launch options of this build; `None` uses the defaults from the settings.
    #[serde(default)]
    pub launch: Option<LaunchOptions>,
    /// Origin of the build.
    pub source: BuildSource,
    /// When the build was installed or added, as a Unix timestamp.
    pub installed_at: u64,
}

impl InstalledBuild {
    /// Release series of the build.
    #[must_use]
    pub fn series(&self) -> Series {
        self.version.series()
    }

    /// Name shown in lists: the custom label, or `Blender <version>`.
    #[must_use]
    pub fn display_name(&self) -> String {
        match &self.label {
            Some(label) if !label.trim().is_empty() => label.clone(),
            _ => format!("Blender {}", self.version),
        }
    }

    /// Path of the main Blender executable.
    #[must_use]
    pub fn executable(&self) -> PathBuf {
        executable_path(&self.path, self.target.os)
    }

    /// Path of `blender-launcher.exe`, which starts Blender without a console window; Windows builds since 2.93 ship it.
    #[must_use]
    pub fn gui_launcher(&self) -> Option<PathBuf> {
        (self.target.os == Os::Windows)
            .then(|| self.path.join("blender-launcher.exe"))
            .filter(|p| p.is_file())
    }

    /// Returns `true` if the executable still exists.
    #[must_use]
    pub fn is_present(&self) -> bool {
        self.executable().is_file()
    }

    /// Folder with the bundled resources of the series, e.g. `<path>/4.2`.
    #[must_use]
    pub fn resources_dir(&self) -> PathBuf {
        let series = self.series().to_string();
        match self.target.os {
            Os::MacOs => self
                .path
                .join("Blender.app/Contents/Resources")
                .join(series),
            _ => self.path.join(series),
        }
    }

    /// Returns `true` if the build stores user files next to the executable.
    ///
    /// Blender 4.2 and later look for a `portable` folder; older releases look for `<series>/config`.
    #[must_use]
    pub fn is_portable(&self) -> bool {
        self.portable_dir().is_some()
    }

    fn portable_dir(&self) -> Option<PathBuf> {
        let modern = self.path.join("portable");
        if modern.is_dir() {
            return Some(modern);
        }
        let legacy = self.resources_dir();
        legacy.join("config").is_dir().then_some(legacy)
    }

    /// Folder with the user's `config/`, `scripts/`, `extensions/` and `datafiles/` for this build.
    #[must_use]
    pub fn user_dir(&self) -> Option<PathBuf> {
        self.portable_dir()
            .or_else(|| blender_user_dir(self.series()))
    }
}

/// Path of the Blender executable inside a build folder for `os`.
#[must_use]
pub fn executable_path(root: &Path, os: Os) -> PathBuf {
    match os {
        Os::Windows => root.join("blender.exe"),
        Os::MacOs => root.join("Blender.app/Contents/MacOS/Blender"),
        Os::Linux => root.join("blender"),
    }
}

/// Metadata stored in [`MARKER_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildMarker {
    /// Blender version.
    pub version: Version,
    /// Platform the build was made for.
    pub target: Target,
    /// Origin of the build.
    pub source: BuildSource,
    /// Installation time as a Unix timestamp.
    pub installed_at: u64,
}

/// Writes the marker file into a build folder.
///
/// # Errors
///
/// Returns [`CoreError::Io`] or [`CoreError::Json`] if the file cannot be written.
pub fn write_marker(root: &Path, marker: &BuildMarker) -> Result<(), CoreError> {
    crate::store::save_json(&root.join(MARKER_FILE), marker)
}

/// Reads the marker file of a build folder, if there is a valid one.
#[must_use]
pub fn read_marker(root: &Path) -> Option<BuildMarker> {
    let text = fs::read_to_string(root.join(MARKER_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// A build found on disk that is not necessarily registered yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedBuild {
    /// Blender version.
    pub version: Version,
    /// Platform the build was made for.
    pub target: Target,
    /// Root folder of the build.
    pub path: PathBuf,
    /// Origin of the build.
    pub source: BuildSource,
    /// Installation time as a Unix timestamp.
    pub installed_at: u64,
}

/// Recognises a Blender build in `root`.
///
/// The marker file is trusted first. Without one, the folder must hold a host executable, and the version comes from the folder name (`blender-4.2.3-windows-x64`) or, failing that, from the resource folder (`4.2`) with patch `0`. A path to `Blender.app` itself is accepted on macOS.
#[must_use]
pub fn detect_build(root: &Path) -> Option<DetectedBuild> {
    let root = if root.extension().is_some_and(|e| e == "app") {
        root.parent()?
    } else {
        root
    };
    if let Some(marker) = read_marker(root) {
        return Some(DetectedBuild {
            version: marker.version,
            target: marker.target,
            path: root.to_owned(),
            source: marker.source,
            installed_at: marker.installed_at,
        });
    }
    let target = Target::host();
    if !executable_path(root, target.os).is_file() {
        return None;
    }
    let version = root
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(version_from_folder_name)
        .or_else(|| version_from_resources(root, target.os))?;
    Some(DetectedBuild {
        version,
        target,
        path: root.to_owned(),
        source: BuildSource::Imported,
        installed_at: now_unix(),
    })
}

/// Extracts the version from a folder name such as `blender-4.2.3-windows-x64` or `Blender 4.2.3`.
fn version_from_folder_name(name: &str) -> Option<Version> {
    let lower = name.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("blender-")
        .or_else(|| lower.strip_prefix("blender "))
        .or_else(|| lower.strip_prefix("blender_"))?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .unwrap_or(rest.len());
    rest.get(..end)?.parse().ok()
}

/// Finds the `major.minor` resource folder of a build and returns its version with patch `0`.
fn version_from_resources(root: &Path, os: Os) -> Option<Version> {
    let base = match os {
        Os::MacOs => root.join("Blender.app/Contents/Resources"),
        _ => root.to_owned(),
    };
    fs::read_dir(base)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str()?.parse::<Series>().ok())
        .max()
        .map(|s| Version::new(s.major, s.minor, 0))
}

/// Lists the builds found directly inside `dir`.
#[must_use]
pub fn scan_dir(dir: &Path) -> Vec<DetectedBuild> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter_map(|p| detect_build(&p))
        .collect()
}

/// The set of installed builds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    /// Registered builds in insertion order.
    #[serde(default)]
    pub builds: Vec<InstalledBuild>,
}

impl Library {
    /// Finds a build by identifier.
    #[must_use]
    pub fn get(&self, id: &BuildId) -> Option<&InstalledBuild> {
        self.builds.iter().find(|b| &b.id == id)
    }

    /// Finds a build by identifier for modification.
    pub fn get_mut(&mut self, id: &BuildId) -> Option<&mut InstalledBuild> {
        self.builds.iter_mut().find(|b| &b.id == id)
    }

    /// Returns `true` if a build is registered at `path`.
    #[must_use]
    pub fn contains_path(&self, path: &Path) -> bool {
        self.builds.iter().any(|b| same_path(&b.path, path))
    }

    /// Returns an identifier based on `version` and `target` that no registered build uses.
    #[must_use]
    pub fn unique_id(&self, version: Version, target: Target) -> BuildId {
        let base = format!("{version}-{target}");
        let mut candidate = base.clone();
        let mut n = 2;
        while self.builds.iter().any(|b| b.id.0 == candidate) {
            candidate = format!("{base}-{n}");
            n += 1;
        }
        BuildId(candidate)
    }

    /// Registers a detected build and returns its new identifier.
    pub fn add_detected(&mut self, detected: DetectedBuild) -> BuildId {
        let id = self.unique_id(detected.version, detected.target);
        self.builds.push(InstalledBuild {
            id: id.clone(),
            version: detected.version,
            target: detected.target,
            path: detected.path,
            label: None,
            favorite: false,
            launch: None,
            source: detected.source,
            installed_at: detected.installed_at,
        });
        id
    }

    /// Removes a build from the registry without touching its files.
    pub fn remove(&mut self, id: &BuildId) -> Option<InstalledBuild> {
        let index = self.builds.iter().position(|b| &b.id == id)?;
        Some(self.builds.remove(index))
    }

    /// Builds sorted from the newest version to the oldest.
    #[must_use]
    pub fn sorted(&self) -> Vec<&InstalledBuild> {
        let mut builds: Vec<_> = self.builds.iter().collect();
        builds.sort_by(|a, b| b.version.cmp(&a.version).then_with(|| a.id.cmp(&b.id)));
        builds
    }

    /// Newest installed build of every series.
    #[must_use]
    pub fn latest_per_series(&self) -> BTreeMap<Series, &InstalledBuild> {
        let mut map: BTreeMap<Series, &InstalledBuild> = BTreeMap::new();
        for build in &self.builds {
            map.entry(build.series())
                .and_modify(|current| {
                    if build.version > current.version {
                        *current = build;
                    }
                })
                .or_insert(build);
        }
        map
    }

    /// Registers every build found in `dirs` that is not registered yet and returns the new identifiers.
    pub fn import_from(&mut self, dirs: &[PathBuf]) -> Vec<BuildId> {
        let mut added = Vec::new();
        for dir in dirs {
            for detected in scan_dir(dir) {
                if !self.contains_path(&detected.path) {
                    added.push(self.add_detected(detected));
                }
            }
        }
        added
    }
}

/// Compares paths after normalising separators, and case on Windows and macOS, whose file systems are case-insensitive by default.
#[must_use]
pub fn same_path(a: &Path, b: &Path) -> bool {
    normalize_path(a) == normalize_path(b)
}

/// Normalises a path for comparison: no verbatim prefix, forward slashes, no trailing slash, lowercase on case-insensitive systems.
#[must_use]
pub fn normalize_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut text = text.replace('\\', "/");
    while text.len() > 1 && text.ends_with('/') {
        text.pop();
    }
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        text.to_lowercase()
    } else {
        text
    }
}

/// Deletes the files of a build.
///
/// # Errors
///
/// Returns [`CoreError::NotABuild`] if the folder holds neither a marker nor an executable, so a mistyped path never wipes unrelated data, and [`CoreError::Io`] if deletion fails.
pub fn delete_build_files(build: &InstalledBuild) -> Result<(), CoreError> {
    let root = &build.path;
    if !root.exists() {
        return Ok(());
    }
    if !root.join(MARKER_FILE).is_file() && !build.executable().is_file() {
        return Err(CoreError::NotABuild(root.clone()));
    }
    fs::remove_dir_all(root).map_err(|e| CoreError::io("delete", root, e))
}

/// Moves the files of a build into `new_parent`, keeping the folder name, and returns the new root.
///
/// A rename is tried first; across drives the folder is copied and the original deleted once the copy is complete.
///
/// # Errors
///
/// Returns [`CoreError::NotABuild`] if the source does not look like a build, [`CoreError::AlreadyExists`] if the destination is taken, and [`CoreError::Io`] if copying or deleting fails. A failed copy removes the partial destination.
pub fn move_build_files(build: &InstalledBuild, new_parent: &Path) -> Result<PathBuf, CoreError> {
    let root = &build.path;
    if !build.executable().is_file() {
        return Err(CoreError::NotABuild(root.clone()));
    }
    let name = root
        .file_name()
        .ok_or_else(|| CoreError::NotABuild(root.clone()))?;
    let dest = new_parent.join(name);
    if dest.exists() {
        return Err(CoreError::AlreadyExists(dest));
    }
    fs::create_dir_all(new_parent).map_err(|e| CoreError::io("create directory", new_parent, e))?;
    if fs::rename(root, &dest).is_ok() {
        return Ok(dest);
    }
    if let Err(err) = copy_dir(root, &dest) {
        let _ = fs::remove_dir_all(&dest);
        return Err(err);
    }
    fs::remove_dir_all(root).map_err(|e| CoreError::io("delete", root, e))?;
    Ok(dest)
}

/// Recursively copies `from` into the new directory `to`, preserving symbolic links on Unix.
fn copy_dir(from: &Path, to: &Path) -> Result<(), CoreError> {
    fs::create_dir_all(to).map_err(|e| CoreError::io("create directory", to, e))?;
    for entry in fs::read_dir(from).map_err(|e| CoreError::io("read", from, e))? {
        let entry = entry.map_err(|e| CoreError::io("read", from, e))?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|e| CoreError::io("inspect", &source, e))?;
        if kind.is_dir() {
            copy_dir(&source, &target)?;
        } else if kind.is_symlink() {
            copy_symlink(&source, &target)?;
        } else {
            fs::copy(&source, &target).map_err(|e| CoreError::io("copy", &source, e))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(source: &Path, target: &Path) -> Result<(), CoreError> {
    let link = fs::read_link(source).map_err(|e| CoreError::io("read link", source, e))?;
    std::os::unix::fs::symlink(link, target).map_err(|e| CoreError::io("create link", target, e))
}

#[cfg(not(unix))]
fn copy_symlink(source: &Path, target: &Path) -> Result<(), CoreError> {
    fs::copy(source, target)
        .map(|_| ())
        .map_err(|e| CoreError::io("copy", source, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::Arch;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kybos-lib-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_build(parent: &Path, folder: &str) -> PathBuf {
        let root = parent.join(folder);
        let exe = executable_path(&root, Os::host());
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(exe, b"").unwrap();
        root
    }

    fn build(id: &str, version: &str) -> InstalledBuild {
        InstalledBuild {
            id: BuildId(id.into()),
            version: version.parse().unwrap(),
            target: Target::host(),
            path: PathBuf::from(id),
            label: None,
            favorite: false,
            launch: None,
            source: BuildSource::Imported,
            installed_at: 0,
        }
    }

    #[test]
    fn folder_names() {
        assert_eq!(
            version_from_folder_name("blender-4.2.3-windows-x64"),
            Some(Version::new(4, 2, 3))
        );
        assert_eq!(
            version_from_folder_name("Blender 4.5.1"),
            Some(Version::new(4, 5, 1))
        );
        assert_eq!(version_from_folder_name("my-blender"), None);
    }

    #[test]
    fn detects_by_folder_name_and_marker() {
        let dir = temp_dir("detect");
        let plain = fake_build(&dir, "blender-4.2.3-linux-x64");
        let detected = detect_build(&plain).unwrap();
        assert_eq!(detected.version, Version::new(4, 2, 3));
        assert_eq!(detected.source, BuildSource::Imported);

        let marked = fake_build(&dir, "custom");
        write_marker(
            &marked,
            &BuildMarker {
                version: Version::new(5, 3, 1),
                target: Target::host(),
                source: BuildSource::Downloaded {
                    url: "u".into(),
                    sha256: None,
                },
                installed_at: 42,
            },
        )
        .unwrap();
        assert_eq!(
            detect_build(&marked).unwrap().version,
            Version::new(5, 3, 1)
        );

        fs::create_dir_all(dir.join("not-a-build")).unwrap();
        assert_eq!(scan_dir(&dir).len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn detects_by_resource_folder() {
        let dir = temp_dir("resources");
        let root = fake_build(&dir, "unnamed");
        let resources = match Os::host() {
            Os::MacOs => root.join("Blender.app/Contents/Resources/4.1"),
            _ => root.join("4.1"),
        };
        fs::create_dir_all(resources).unwrap();
        assert_eq!(detect_build(&root).unwrap().version, Version::new(4, 1, 0));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unique_ids_and_sorting() {
        let mut library = Library::default();
        let target = Target {
            os: Os::Linux,
            arch: Arch::X64,
        };
        let v = Version::new(4, 2, 3);
        assert_eq!(library.unique_id(v, target).0, "4.2.3-linux-x64");
        library.builds.push(build("4.2.3-linux-x64", "4.2.3"));
        assert_eq!(library.unique_id(v, target).0, "4.2.3-linux-x64-2");

        library.builds.push(build("b", "5.3.1"));
        library.builds.push(build("c", "4.2.9"));
        let order: Vec<_> = library.sorted().iter().map(|b| b.id.0.clone()).collect();
        assert_eq!(order, ["b", "c", "4.2.3-linux-x64"]);

        let latest = library.latest_per_series();
        assert_eq!(latest[&Series::new(4, 2)].id.0, "c");
        assert!(library.remove(&BuildId("c".into())).is_some());
        assert!(library.get(&BuildId("c".into())).is_none());
    }

    #[test]
    fn import_skips_registered_paths() {
        let dir = temp_dir("import");
        fake_build(&dir, "blender-4.2.3-x");
        fake_build(&dir, "blender-5.3.0-x");
        let mut library = Library::default();
        assert_eq!(library.import_from(std::slice::from_ref(&dir)).len(), 2);
        assert!(library.import_from(std::slice::from_ref(&dir)).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_to_delete_unknown_folders() {
        let dir = temp_dir("delete");
        fs::write(dir.join("precious.txt"), b"data").unwrap();
        let mut b = build("x", "4.2.3");
        b.path = dir.clone();
        assert!(matches!(
            delete_build_files(&b),
            Err(CoreError::NotABuild(_))
        ));
        assert!(dir.join("precious.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn moves_build_folders() {
        let dir = temp_dir("move");
        let root = fake_build(&dir.join("a"), "blender-4.2.3-x");
        let mut b = build("x", "4.2.3");
        b.path = root.clone();
        let dest = move_build_files(&b, &dir.join("b")).unwrap();
        assert!(!root.exists());
        assert!(executable_path(&dest, Os::host()).is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn path_normalisation() {
        assert_eq!(
            normalize_path(Path::new("/a/b/")),
            normalize_path(Path::new("/a/b"))
        );
        assert!(same_path(Path::new(r"\\?\C:\x"), Path::new(r"C:\x")));
    }
}
