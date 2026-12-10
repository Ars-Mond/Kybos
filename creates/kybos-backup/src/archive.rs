//! Writing and applying profile archives.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use kybos_core::Os;
use kybos_core::time::now_unix;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::category::{Category, Rule, is_ignored};
use crate::error::BackupError;
use crate::manifest::{CategorySummary, Entry, FORMAT, Manifest, SCHEMA, Source, summarize};

const MANIFEST_FILE: &str = "manifest.json";
const LAUNCHER_FILE: &str = "launcher.json";
const FILES_PREFIX: &str = "files/";
const STAGING_DIR: &str = ".kybos-import";

/// A file chosen for export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// Category the file belongs to.
    pub category: Category,
    /// Path relative to the user folder, with `/` separators.
    pub relative: String,
    /// Absolute path on disk.
    pub absolute: PathBuf,
    /// Size in bytes at planning time.
    pub size: u64,
}

/// The files an export will write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlan {
    /// Blender user folder the files come from.
    pub user_dir: PathBuf,
    /// Files in a stable order.
    pub files: Vec<PlannedFile>,
    /// Whether the launcher settings are included.
    pub include_launcher: bool,
}

impl ExportPlan {
    /// Per-category totals.
    #[must_use]
    pub fn summary(&self) -> Vec<CategorySummary> {
        summarize(
            self.files.iter().map(|f| (f.category, f.size)),
            self.include_launcher,
        )
    }

    /// Total size of the planned files in bytes.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// Collects the files of `categories` in `user_dir`.
///
/// Missing files and folders are skipped, as are Python byte-code caches and symbolic links, which may point outside the user folder.
///
/// # Errors
///
/// Returns [`BackupError::Io`] if an existing folder cannot be read.
pub fn plan_export(user_dir: &Path, categories: &[Category]) -> Result<ExportPlan, BackupError> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for &category in categories {
        for rule in category.rules() {
            match rule {
                Rule::File(relative) => {
                    let absolute = user_dir.join(relative);
                    if let Ok(meta) = fs::symlink_metadata(&absolute)
                        && meta.is_file()
                        && seen.insert((*relative).to_owned())
                    {
                        files.push(PlannedFile {
                            category,
                            relative: (*relative).to_owned(),
                            absolute,
                            size: meta.len(),
                        });
                    }
                }
                Rule::Dir { path, exclude } => {
                    let absolute = user_dir.join(path);
                    if absolute.is_dir() {
                        walk(&absolute, path, exclude, category, &mut seen, &mut files)?;
                    }
                }
            }
        }
    }
    Ok(ExportPlan {
        user_dir: user_dir.to_owned(),
        files,
        include_launcher: categories.contains(&Category::Launcher),
    })
}

fn walk(
    dir: &Path,
    relative: &str,
    exclude: &[&str],
    category: Category,
    seen: &mut HashSet<String>,
    files: &mut Vec<PlannedFile>,
) -> Result<(), BackupError> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| BackupError::io("read", dir, e))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            log::warn!("skipping a file with a non-UTF-8 name in {}", dir.display());
            continue;
        };
        if exclude.contains(&name.as_str()) || is_ignored(&name) {
            continue;
        }
        let path = entry.path();
        let child = format!("{relative}/{name}");
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk(&path, &child, &[], category, seen, files)?;
        } else if kind.is_file() {
            let size = entry.metadata().map_or(0, |m| m.len());
            if seen.insert(child.clone()) {
                files.push(PlannedFile {
                    category,
                    relative: child,
                    absolute: path,
                    size,
                });
            }
        }
    }
    Ok(())
}

/// Lowercase hexadecimal form of a digest.
fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Copies `reader` into `writer` and returns the byte count and SHA-256.
fn copy_hashed(
    reader: &mut impl Read,
    writer: &mut impl Write,
    on_chunk: &mut dyn FnMut(u64),
) -> io::Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 128 * 1024];
    let mut total = 0_u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let chunk = buffer.get(..read).unwrap_or_default();
        hasher.update(chunk);
        writer.write_all(chunk)?;
        let read = u64::try_from(read).unwrap_or(u64::MAX);
        total = total.saturating_add(read);
        on_chunk(read);
    }
    Ok((total, to_hex(&hasher.finalize())))
}

/// Packs a plan into a profile at `dest`.
///
/// `launcher` is stored as `launcher.json` when the plan includes [`Category::Launcher`]. The archive is written to `<dest>.part` and renamed when complete. `on_progress` receives the bytes written and the planned total.
///
/// # Errors
///
/// Returns [`BackupError::Io`] if a file cannot be read or the archive cannot be written, [`BackupError::Zip`] for container errors and [`BackupError::Json`] if the documents cannot be serialized.
pub fn write_archive(
    plan: &ExportPlan,
    source: Source,
    launcher: Option<&serde_json::Value>,
    dest: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<Manifest, BackupError> {
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let result = write_archive_to(plan, source, launcher, &part, on_progress);
    match result {
        Ok(manifest) => {
            fs::rename(&part, dest).map_err(|e| BackupError::io("move", &part, e))?;
            Ok(manifest)
        }
        Err(err) => {
            let _ = fs::remove_file(&part);
            Err(err)
        }
    }
}

fn write_archive_to(
    plan: &ExportPlan,
    source: Source,
    launcher: Option<&serde_json::Value>,
    path: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<Manifest, BackupError> {
    let zip_error = |source| BackupError::Zip {
        path: path.to_owned(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| BackupError::io("create directory", parent, e))?;
    }
    let file = File::create(path).map_err(|e| BackupError::io("create", path, e))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let total = plan.total_bytes();
    let mut done = 0_u64;
    let mut entries = Vec::with_capacity(plan.files.len());
    for planned in &plan.files {
        let mut input = BufReader::new(
            File::open(&planned.absolute)
                .map_err(|e| BackupError::io("open", &planned.absolute, e))?,
        );
        let large = planned.size >= u64::from(u32::MAX);
        zip.start_file(
            format!("{FILES_PREFIX}{}", planned.relative),
            options.large_file(large),
        )
        .map_err(zip_error)?;
        let (size, sha256) = copy_hashed(&mut input, &mut zip, &mut |n| {
            done = done.saturating_add(n);
            on_progress(done, total);
        })
        .map_err(|e| BackupError::io("pack", &planned.absolute, e))?;
        entries.push(Entry {
            category: planned.category,
            path: planned.relative.clone(),
            size,
            sha256,
        });
    }
    let launcher = launcher.filter(|_| plan.include_launcher);
    if let Some(settings) = launcher {
        let json = serde_json::to_vec_pretty(settings).map_err(|source| BackupError::Json {
            file: LAUNCHER_FILE,
            source,
        })?;
        zip.start_file(LAUNCHER_FILE, options).map_err(zip_error)?;
        zip.write_all(&json)
            .map_err(|e| BackupError::io("write", path, e))?;
    }
    let manifest = Manifest {
        format: FORMAT.to_owned(),
        schema: SCHEMA,
        created_at: now_unix(),
        generator: concat!("Kybos ", env!("CARGO_PKG_VERSION")).to_owned(),
        source,
        launcher: launcher.is_some(),
        entries,
    };
    let json = serde_json::to_vec_pretty(&manifest).map_err(|source| BackupError::Json {
        file: MANIFEST_FILE,
        source,
    })?;
    zip.start_file(MANIFEST_FILE, options).map_err(zip_error)?;
    zip.write_all(&json)
        .map_err(|e| BackupError::io("write", path, e))?;
    let file = zip.finish().map_err(zip_error)?;
    file.sync_all()
        .map_err(|e| BackupError::io("write", path, e))?;
    Ok(manifest)
}

/// An opened and validated profile.
#[derive(Debug, Clone)]
pub struct ProfileArchive {
    /// Location of the archive.
    pub path: PathBuf,
    /// Its manifest.
    pub manifest: Manifest,
    /// Launcher settings, if the profile has them.
    pub launcher: Option<serde_json::Value>,
}

/// Turns a manifest path into a relative path, rejecting anything that could leave the user folder: absolute paths, drive letters, backslashes, empty, `.` and `..` components.
fn safe_relative(path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.starts_with('/') || path.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return None;
        }
        out.push(component);
    }
    Some(out)
}

fn read_member(
    zip: &mut ZipArchive<BufReader<File>>,
    name: &str,
    archive: &Path,
) -> Result<Option<String>, BackupError> {
    let mut member = match zip.by_name(name) {
        Ok(member) => member,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(source) => {
            return Err(BackupError::Zip {
                path: archive.to_owned(),
                source,
            });
        }
    };
    let mut text = String::new();
    member
        .read_to_string(&mut text)
        .map_err(|e| BackupError::io("read", archive, e))?;
    Ok(Some(text))
}

fn open_zip(path: &Path) -> Result<ZipArchive<BufReader<File>>, BackupError> {
    let file = File::open(path).map_err(|e| BackupError::io("open", path, e))?;
    ZipArchive::new(BufReader::new(file)).map_err(|source| BackupError::Zip {
        path: path.to_owned(),
        source,
    })
}

/// Opens a profile and validates its manifest.
///
/// # Errors
///
/// Returns [`BackupError::NotAProfile`] if the archive has no Kybos manifest, [`BackupError::UnsupportedSchema`] if it is newer than this crate understands, [`BackupError::UnsafePath`] if an entry would escape the user folder, and I/O, zip or JSON errors otherwise.
pub fn open_archive(path: &Path) -> Result<ProfileArchive, BackupError> {
    let mut zip = open_zip(path)?;
    let text = read_member(&mut zip, MANIFEST_FILE, path)?
        .ok_or_else(|| BackupError::NotAProfile(path.to_owned()))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|source| BackupError::Json {
        file: MANIFEST_FILE,
        source,
    })?;
    if manifest.format != FORMAT {
        return Err(BackupError::NotAProfile(path.to_owned()));
    }
    if manifest.schema > SCHEMA {
        return Err(BackupError::UnsupportedSchema(manifest.schema));
    }
    if let Some(entry) = manifest
        .entries
        .iter()
        .find(|e| safe_relative(&e.path).is_none() || !e.category.is_file_based())
    {
        return Err(BackupError::UnsafePath(entry.path.clone()));
    }
    let launcher = if manifest.launcher {
        let text = read_member(&mut zip, LAUNCHER_FILE, path)?
            .ok_or_else(|| BackupError::Damaged(LAUNCHER_FILE.to_owned()))?;
        Some(
            serde_json::from_str(&text).map_err(|source| BackupError::Json {
                file: LAUNCHER_FILE,
                source,
            })?,
        )
    } else {
        None
    };
    Ok(ProfileArchive {
        path: path.to_owned(),
        manifest,
        launcher,
    })
}

/// What to do with files that already exist in the target user folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Conflict {
    /// Replace them.
    #[default]
    Overwrite,
    /// Keep them and skip the profile's copy.
    Skip,
}

/// Parameters of an import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOptions {
    /// Categories to apply.
    pub categories: Vec<Category>,
    /// Handling of existing files.
    pub conflict: Conflict,
    /// Where to save the files that will be replaced, as a profile that can be imported to undo the import.
    pub backup_to: Option<PathBuf>,
}

/// Result of an import.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportReport {
    /// Files written.
    pub written: usize,
    /// Existing files kept because of [`Conflict::Skip`].
    pub skipped: usize,
    /// Backup profile of the replaced files, if one was written.
    pub backup: Option<PathBuf>,
    /// Launcher settings to apply, if requested and present.
    pub launcher: Option<serde_json::Value>,
}

/// Applies a profile to the Blender user folder `user_dir`.
///
/// Files are first unpacked into a staging folder inside `user_dir` and checked against their SHA-256; only when every file is intact are they moved into place, so a damaged profile changes nothing. `on_progress` receives the bytes unpacked and the total.
///
/// # Errors
///
/// Returns [`BackupError::Damaged`] if a file is missing or corrupt, and I/O or zip errors otherwise.
pub fn import_archive(
    archive: &ProfileArchive,
    user_dir: &Path,
    options: &ImportOptions,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<ImportReport, BackupError> {
    let mut selected = Vec::new();
    let mut replaced = Vec::new();
    let mut skipped = 0;
    for entry in archive
        .manifest
        .entries
        .iter()
        .filter(|e| options.categories.contains(&e.category))
    {
        let relative = safe_relative(&entry.path)
            .ok_or_else(|| BackupError::UnsafePath(entry.path.clone()))?;
        let target = user_dir.join(&relative);
        if target.exists() {
            if options.conflict == Conflict::Skip {
                skipped += 1;
                continue;
            }
            replaced.push(PlannedFile {
                category: entry.category,
                relative: entry.path.clone(),
                size: fs::metadata(&target).map_or(0, |m| m.len()),
                absolute: target.clone(),
            });
        }
        selected.push((entry, target));
    }

    let backup = match &options.backup_to {
        Some(path) if !replaced.is_empty() => {
            let plan = ExportPlan {
                user_dir: user_dir.to_owned(),
                files: replaced,
                include_launcher: false,
            };
            let source = Source {
                blender_version: None,
                series: None,
                os: Os::host(),
            };
            write_archive(&plan, source, None, path, &mut |_, _| {})?;
            Some(path.clone())
        }
        _ => None,
    };

    let staging = user_dir.join(STAGING_DIR);
    let _ = fs::remove_dir_all(&staging);
    let staged = stage_files(archive, &selected, &staging, on_progress);
    let result = staged.and_then(|staged| {
        for (staged_path, target) in &staged {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| BackupError::io("create directory", parent, e))?;
            }
            fs::rename(staged_path, target).map_err(|e| BackupError::io("replace", target, e))?;
        }
        Ok(staged.len())
    });
    let _ = fs::remove_dir_all(&staging);
    let written = result?;

    let launcher = archive
        .launcher
        .clone()
        .filter(|_| options.categories.contains(&Category::Launcher));
    Ok(ImportReport {
        written,
        skipped,
        backup,
        launcher,
    })
}

/// Unpacks and verifies the selected entries into `staging`, returning `(staged file, final target)` pairs.
fn stage_files(
    archive: &ProfileArchive,
    selected: &[(&Entry, PathBuf)],
    staging: &Path,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<(PathBuf, PathBuf)>, BackupError> {
    let mut zip = open_zip(&archive.path)?;
    let total: u64 = selected.iter().map(|(e, _)| e.size).sum();
    let mut done = 0_u64;
    let mut staged = Vec::with_capacity(selected.len());
    for (index, (entry, target)) in selected.iter().enumerate() {
        let name = format!("{FILES_PREFIX}{}", entry.path);
        let mut member = match zip.by_name(&name) {
            Ok(member) => member,
            Err(zip::result::ZipError::FileNotFound) => {
                return Err(BackupError::Damaged(format!("{} is missing", entry.path)));
            }
            Err(source) => {
                return Err(BackupError::Zip {
                    path: archive.path.clone(),
                    source,
                });
            }
        };
        let staged_path = staging.join(index.to_string());
        if let Some(parent) = staged_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| BackupError::io("create directory", parent, e))?;
        }
        let mut out =
            File::create(&staged_path).map_err(|e| BackupError::io("create", &staged_path, e))?;
        let (_, sha256) = copy_hashed(&mut member, &mut out, &mut |n| {
            done = done.saturating_add(n);
            on_progress(done, total);
        })
        .map_err(|e| BackupError::io("unpack", &staged_path, e))?;
        if sha256 != entry.sha256 {
            return Err(BackupError::Damaged(format!(
                "{} does not match its checksum",
                entry.path
            )));
        }
        staged.push((staged_path, target.clone()));
    }
    Ok(staged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kybos-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn sample_user_dir(root: &Path) {
        put(root, "config/userpref.blend", "prefs");
        put(root, "config/startup.blend", "startup");
        put(root, "scripts/addons/tool/__init__.py", "addon");
        put(root, "scripts/addons/tool/__pycache__/x.pyc", "cache");
        put(root, "scripts/presets/interface_theme/dark.xml", "theme");
        put(root, "scripts/presets/camera/a.py", "preset");
        put(root, "extensions/blender_org/ext/__init__.py", "ext");
        put(root, "extensions/.cache/listing.json", "skip");
    }

    fn source() -> Source {
        Source {
            blender_version: Some("4.2.3".into()),
            series: Some(kybos_core::Series::new(4, 2)),
            os: Os::host(),
        }
    }

    #[test]
    fn plans_by_category_and_skips_caches() {
        let dir = temp_dir("plan");
        sample_user_dir(&dir);
        let plan = plan_export(&dir, &Category::ALL).unwrap();
        let paths: Vec<_> = plan.files.iter().map(|f| f.relative.as_str()).collect();
        assert!(paths.contains(&"config/userpref.blend"));
        assert!(paths.contains(&"scripts/addons/tool/__init__.py"));
        assert!(paths.contains(&"extensions/blender_org/ext/__init__.py"));
        assert!(
            !paths
                .iter()
                .any(|p| p.contains("__pycache__") || p.contains(".cache"))
        );
        let theme = plan
            .files
            .iter()
            .find(|f| f.relative.ends_with("dark.xml"))
            .unwrap();
        assert_eq!(theme.category, Category::Themes);
        let preset = plan
            .files
            .iter()
            .find(|f| f.relative.ends_with("camera/a.py"))
            .unwrap();
        assert_eq!(preset.category, Category::Presets);
        assert!(plan.include_launcher);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn roundtrip_with_backup() {
        let dir = temp_dir("roundtrip");
        let from = dir.join("from");
        let to = dir.join("to");
        sample_user_dir(&from);
        put(&to, "config/userpref.blend", "old prefs");

        let plan = plan_export(&from, &Category::ALL).unwrap();
        let launcher = serde_json::json!({"favorite": true});
        let archive_path = dir.join("profile.zip");
        let manifest = write_archive(
            &plan,
            source(),
            Some(&launcher),
            &archive_path,
            &mut |_, _| {},
        )
        .unwrap();
        assert!(manifest.launcher);
        assert!(!dir.join("profile.zip.part").exists());

        let archive = open_archive(&archive_path).unwrap();
        assert_eq!(archive.manifest.entries.len(), plan.files.len());
        assert_eq!(archive.launcher.as_ref(), Some(&launcher));

        let backup = dir.join("backup.zip");
        let report = import_archive(
            &archive,
            &to,
            &ImportOptions {
                categories: Category::ALL.to_vec(),
                conflict: Conflict::Overwrite,
                backup_to: Some(backup.clone()),
            },
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(report.written, plan.files.len());
        assert_eq!(report.launcher, Some(launcher));
        assert_eq!(
            fs::read_to_string(to.join("config/userpref.blend")).unwrap(),
            "prefs"
        );
        assert!(to.join("scripts/addons/tool/__init__.py").is_file());
        assert!(!to.join(STAGING_DIR).exists());

        let undo = open_archive(&backup).unwrap();
        assert_eq!(undo.manifest.entries.len(), 1);
        assert_eq!(undo.manifest.entries[0].path, "config/userpref.blend");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn skip_keeps_existing_files_and_filters_categories() {
        let dir = temp_dir("skip");
        let from = dir.join("from");
        let to = dir.join("to");
        sample_user_dir(&from);
        put(&to, "config/userpref.blend", "mine");
        let plan = plan_export(&from, &[Category::Preferences, Category::Startup]).unwrap();
        let path = dir.join("p.zip");
        write_archive(&plan, source(), None, &path, &mut |_, _| {}).unwrap();
        let archive = open_archive(&path).unwrap();
        let report = import_archive(
            &archive,
            &to,
            &ImportOptions {
                categories: vec![Category::Preferences, Category::Startup],
                conflict: Conflict::Skip,
                backup_to: None,
            },
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!((report.written, report.skipped), (1, 1));
        assert_eq!(
            fs::read_to_string(to.join("config/userpref.blend")).unwrap(),
            "mine"
        );
        assert!(to.join("config/startup.blend").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_foreign_and_unsafe_archives() {
        let dir = temp_dir("reject");
        let plain = dir.join("plain.zip");
        let mut zip = ZipWriter::new(File::create(&plain).unwrap());
        zip.start_file("readme.txt", SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        assert!(matches!(
            open_archive(&plain),
            Err(BackupError::NotAProfile(_))
        ));

        let evil = dir.join("evil.zip");
        let manifest = Manifest {
            format: FORMAT.into(),
            schema: SCHEMA,
            created_at: 0,
            generator: "test".into(),
            source: source(),
            launcher: false,
            entries: vec![Entry {
                category: Category::Addons,
                path: "../../outside.py".into(),
                size: 0,
                sha256: String::new(),
            }],
        };
        let mut zip = ZipWriter::new(File::create(&evil).unwrap());
        zip.start_file(MANIFEST_FILE, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.finish().unwrap();
        assert!(matches!(
            open_archive(&evil),
            Err(BackupError::UnsafePath(_))
        ));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_file_changes_nothing() {
        let dir = temp_dir("damaged");
        let to = dir.join("to");
        put(&to, "config/userpref.blend", "keep");
        let manifest = Manifest {
            format: FORMAT.into(),
            schema: SCHEMA,
            created_at: 0,
            generator: "test".into(),
            source: source(),
            launcher: false,
            entries: vec![Entry {
                category: Category::Preferences,
                path: "config/userpref.blend".into(),
                size: 3,
                sha256: "0".repeat(64),
            }],
        };
        let path = dir.join("bad.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        zip.start_file(MANIFEST_FILE, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap())
            .unwrap();
        zip.start_file("files/config/userpref.blend", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"new").unwrap();
        zip.finish().unwrap();

        let archive = open_archive(&path).unwrap();
        let result = import_archive(
            &archive,
            &to,
            &ImportOptions {
                categories: vec![Category::Preferences],
                conflict: Conflict::Overwrite,
                backup_to: None,
            },
            &mut |_, _| {},
        );
        assert!(matches!(result, Err(BackupError::Damaged(_))));
        assert_eq!(
            fs::read_to_string(to.join("config/userpref.blend")).unwrap(),
            "keep"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn safe_paths() {
        assert!(safe_relative("config/userpref.blend").is_some());
        for bad in ["", "/etc/passwd", "a/../b", "C:/x", r"a\b", "a//b", "./a"] {
            assert!(safe_relative(bad).is_none(), "{bad} accepted");
        }
    }
}
