//! Discovery of the add-ons and extensions of one build, merged with the enabled list from the preferences.
//!
//! The folders and their order follow Blender's `addon_utils`: the bundled `scripts` folder first, then the user's `scripts` folder, then the script directories from the preferences, and from Blender 4.2 on the enabled extension repositories. The first module with a given name wins, as in Blender.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use kybos_core::paths::blender_system_dir;
use kybos_core::{InstalledBuild, Version};

use crate::bl_info::{BlInfo, read_bl_info};
use crate::manifest::{MANIFEST_FILE, Manifest, read_manifest};
use crate::prefs::{Preferences, Repo, RepoLocation, read_preferences};

/// First Blender version with extensions; it also moved the bundled add-ons to `scripts/addons_core`.
const EXTENSIONS_SINCE: Version = Version::new(4, 2, 0);
/// Preferences written before this file version have no extension repositories, so Blender adds its default ones on load.
const REPOS_SINCE_FILE_VERSION: u32 = 402;
/// Package that holds every extension: `bl_ext.<repository>.<extension>`.
const EXTENSION_PACKAGE: &str = "bl_ext";

/// How an add-on is packaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A Python module or package with a `bl_info` dictionary in an `addons` folder.
    Legacy,
    /// A package with `blender_manifest.toml` in an extension repository, available since Blender 4.2.
    Extension,
}

/// Who installed an add-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Shipped with the build.
    Bundled,
    /// Installed by the user: the user folder, a script directory from the preferences or a user repository.
    User,
    /// Installed into the system extension folder shared by all users of the machine.
    System,
}

/// Whether an add-on is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    /// Installed and enabled in the preferences.
    Enabled,
    /// Installed but not enabled, or the preferences are unknown.
    Disabled,
    /// Enabled in the preferences, but no files were found.
    Missing,
}

/// An add-on or extension of a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addon {
    /// Import name that the preferences store, e.g. `node_wrangler` or `bl_ext.blender_org.node_wrangler`.
    pub module: String,
    /// Name from `bl_info` or the manifest, or the module name when there is none.
    pub name: String,
    /// Version as written by the author, e.g. `1.2.3`.
    pub version: Option<String>,
    /// Author or maintainer without e-mail addresses.
    pub author: Option<String>,
    /// Description from `bl_info` or the manifest's tagline.
    pub description: Option<String>,
    /// Category from `bl_info`; extensions have tags instead.
    pub category: Option<String>,
    /// Legacy add-on or extension.
    pub kind: Kind,
    /// Bundled, user or system installation.
    pub origin: Origin,
    /// Enabled, disabled or missing.
    pub state: State,
    /// Name of the extension repository, for extensions.
    pub repo: Option<String>,
    /// Absolute path of the add-on's folder, or of its file for a single-file add-on; `None` when missing.
    pub path: Option<PathBuf>,
}

/// What became of the preferences file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefsState {
    /// The file was read, so the enabled states are known.
    Loaded,
    /// Blender has not saved preferences for this build; it starts with factory settings, which are not stored in a file.
    Missing,
    /// The file exists but cannot be read; the text says why.
    Unreadable(String),
}

/// Result of [`scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Add-ons in discovery order, followed by the enabled ones that are missing.
    pub addons: Vec<Addon>,
    /// The preferences file that was looked for; `None` when the build has no user folder.
    pub prefs_path: Option<PathBuf>,
    /// Whether the preferences were read.
    pub prefs: PrefsState,
}

/// The folders of a build to scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRequest {
    /// Version of the build, which decides the folder layout.
    pub version: Version,
    /// The build's `<series>` folder with the bundled `scripts`.
    pub resources_dir: PathBuf,
    /// The user folder with `config`, `scripts` and `extensions`.
    pub user_dir: Option<PathBuf>,
    /// The system-wide resource folder, which Blender prefers to `resources_dir` when it exists.
    pub system_dir: Option<PathBuf>,
}

impl ScanRequest {
    /// The folders Blender uses for `build` on this machine.
    #[must_use]
    pub fn for_build(build: &InstalledBuild) -> Self {
        Self {
            version: build.version,
            resources_dir: build.resources_dir(),
            user_dir: build.user_dir(),
            system_dir: blender_system_dir(build.series()),
        }
    }
}

/// Lists the add-ons and extensions of a build and marks the ones its preferences enable.
///
/// Nothing is imported or executed: metadata is read the way Blender reads it to fill its add-on list. Unreadable files are skipped and logged.
#[must_use]
pub fn scan(request: &ScanRequest) -> Report {
    let prefs_path = request
        .user_dir
        .as_ref()
        .map(|dir| dir.join("config").join("userpref.blend"));
    let (prefs, prefs_state) = load_preferences(prefs_path.as_deref());
    let enabled = prefs
        .as_ref()
        .map(|p| p.enabled.as_slice())
        .unwrap_or_default();
    let script_dirs = prefs
        .as_ref()
        .map(|p| p.script_dirs.as_slice())
        .unwrap_or_default();
    let modern = request.version >= EXTENSIONS_SINCE;
    let mut collector = Collector::new(enabled);
    for (dir, origin) in legacy_dirs(request, script_dirs, modern) {
        for module in module_files(&dir, true) {
            collector.add_legacy(module, origin);
        }
    }
    let repos = if modern {
        prefs
            .as_ref()
            .filter(|p| p.file_version >= REPOS_SINCE_FILE_VERSION)
            .and_then(|p| p.repos.clone())
            .unwrap_or_else(default_repos)
    } else {
        Vec::new()
    };
    for repo in repos.iter().filter(|r| r.enabled) {
        let Some(dir) = repo_dir(repo, request) else {
            continue;
        };
        let origin = match repo.location {
            RepoLocation::System => Origin::System,
            RepoLocation::Custom(_) | RepoLocation::User => Origin::User,
        };
        // Inside a repository the name `modules` is an ordinary extension id.
        for module in module_files(&dir, false) {
            collector.add_extension(module, repo, origin);
        }
    }
    Report {
        addons: collector.finish(&repos),
        prefs_path,
        prefs: prefs_state,
    }
}

fn load_preferences(path: Option<&Path>) -> (Option<Preferences>, PrefsState) {
    let Some(path) = path.filter(|p| p.is_file()) else {
        return (None, PrefsState::Missing);
    };
    match read_preferences(path) {
        Ok(prefs) => (Some(prefs), PrefsState::Loaded),
        Err(err) => {
            log::warn!("cannot read the preferences {}: {err}", path.display());
            (None, PrefsState::Unreadable(err.to_string()))
        }
    }
}

/// The repositories Blender creates when the preferences have none: the online platform, a local user repository and the system repository.
fn default_repos() -> Vec<Repo> {
    [
        ("extensions.blender.org", "blender_org", RepoLocation::User),
        ("User Default", "user_default", RepoLocation::User),
        ("System", "system", RepoLocation::System),
    ]
    .into_iter()
    .map(|(name, module, location)| Repo {
        name: name.to_owned(),
        module: module.to_owned(),
        enabled: true,
        location,
    })
    .collect()
}

/// The first candidate that is an existing directory.
fn first_dir(candidates: impl IntoIterator<Item = Option<PathBuf>>) -> Option<PathBuf> {
    candidates.into_iter().flatten().find(|dir| dir.is_dir())
}

/// Folders with legacy add-ons in the order `addon_utils.paths` returns them.
///
/// From Blender 4.2 the bundled folder holds `addons_core` and every other folder `addons`; before, every folder may hold `addons` and `addons_contrib`.
fn legacy_dirs(
    request: &ScanRequest,
    script_dirs: &[PathBuf],
    modern: bool,
) -> Vec<(PathBuf, Origin)> {
    let bundled = first_dir([
        request.system_dir.as_ref().map(|dir| dir.join("scripts")),
        Some(request.resources_dir.join("scripts")),
    ]);
    let user = request.user_dir.as_ref().map(|dir| dir.join("scripts"));
    let mut dirs = Vec::new();
    if modern {
        dirs.extend(bundled.map(|dir| (dir.join("addons_core"), Origin::Bundled)));
        dirs.extend(user.map(|dir| (dir.join("addons"), Origin::User)));
        dirs.extend(
            script_dirs
                .iter()
                .map(|dir| (dir.join("addons"), Origin::User)),
        );
    } else {
        let bases: Vec<(PathBuf, Origin)> = bundled
            .map(|dir| (dir, Origin::Bundled))
            .into_iter()
            .chain(user.map(|dir| (dir, Origin::User)))
            .chain(script_dirs.iter().map(|dir| (dir.clone(), Origin::User)))
            .collect();
        for folder in ["addons", "addons_contrib"] {
            dirs.extend(
                bases
                    .iter()
                    .map(|(base, origin)| (base.join(folder), *origin)),
            );
        }
    }
    // Blender drops repeated script paths, so a folder is scanned once.
    let mut seen = HashSet::new();
    dirs.retain(|(dir, _)| seen.insert(dir.clone()));
    dirs
}

/// Folder of an extension repository, as `BKE_preferences_extension_repo_dirpath_get` resolves it.
fn repo_dir(repo: &Repo, request: &ScanRequest) -> Option<PathBuf> {
    match &repo.location {
        RepoLocation::Custom(dir) => Some(dir.clone()).filter(|d| !d.as_os_str().is_empty()),
        RepoLocation::User => Some(
            request
                .user_dir
                .as_ref()?
                .join("extensions")
                .join(&repo.module),
        ),
        RepoLocation::System => Some(
            first_dir([
                request
                    .system_dir
                    .as_ref()
                    .map(|dir| dir.join("extensions")),
                Some(request.resources_dir.join("extensions")),
            ])?
            .join(&repo.module),
        ),
    }
}

/// A module found in an add-on folder.
#[derive(Debug)]
struct ModuleFile {
    /// Import name without the package prefix.
    name: String,
    /// `__init__.py` of a package, or the module file itself.
    source: PathBuf,
    /// The package folder, or the module file.
    path: PathBuf,
}

/// Importable modules of `dir`, as `bpy.path.module_names` lists them: `*.py` files and folders with `__init__.py` that do not start with a dot, sorted by name.
fn module_files(dir: &Path, skip_modules_folder: bool) -> Vec<ModuleFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .filter_map(|name| {
            if skip_modules_folder && name == "modules" {
                return None;
            }
            if name != "__init__.py"
                && let Some(stem) = name.strip_suffix(".py")
            {
                let path = dir.join(&name);
                return Some(ModuleFile {
                    name: stem.to_owned(),
                    source: path.clone(),
                    path,
                });
            }
            if name.starts_with('.') {
                return None;
            }
            let path = dir.join(&name);
            let source = path.join("__init__.py");
            source
                .is_file()
                .then_some(ModuleFile { name, source, path })
        })
        .collect()
}

/// Gathers add-ons in discovery order and tracks the module names already taken.
struct Collector<'a> {
    enabled: &'a [String],
    enabled_set: HashSet<&'a str>,
    taken: HashSet<String>,
    addons: Vec<Addon>,
}

impl<'a> Collector<'a> {
    fn new(enabled: &'a [String]) -> Self {
        Self {
            enabled,
            enabled_set: enabled.iter().map(String::as_str).collect(),
            taken: HashSet::new(),
            addons: Vec::new(),
        }
    }

    fn state(&self, module: &str) -> State {
        if self.enabled_set.contains(module) {
            State::Enabled
        } else {
            State::Disabled
        }
    }

    fn add_legacy(&mut self, module: ModuleFile, origin: Origin) {
        if self.taken.contains(&module.name) {
            log::debug!(
                "add-on {} at {} is shadowed by an earlier one",
                module.name,
                module.path.display()
            );
            return;
        }
        let info = read_bl_info(&module.source).unwrap_or_else(|err| {
            log::debug!("cannot read {}: {err}", module.source.display());
            None
        });
        let state = self.state(&module.name);
        // Blender lists only modules with `bl_info`; one without it is kept when the preferences enable it.
        let Some(info) = info.or_else(|| (state == State::Enabled).then(BlInfo::default)) else {
            return;
        };
        self.taken.insert(module.name.clone());
        self.addons.push(Addon {
            name: info.name.unwrap_or_else(|| module.name.clone()),
            version: info.version,
            author: info.author.as_deref().and_then(clean_author),
            description: info.description,
            category: info.category,
            kind: Kind::Legacy,
            origin,
            state,
            repo: None,
            path: Some(absolute(module.path)),
            module: module.name,
        });
    }

    fn add_extension(&mut self, module: ModuleFile, repo: &Repo, origin: Origin) {
        let full = format!("{EXTENSION_PACKAGE}.{}.{}", repo.module, module.name);
        if self.taken.contains(&full) {
            return;
        }
        // Blender reads the manifest next to the module's source; a stray `.py` file in the repository root has none.
        let manifest = module
            .source
            .parent()
            .and_then(|dir| read_manifest(&dir.join(MANIFEST_FILE)));
        let state = self.state(&full);
        let Some(manifest) = manifest.or_else(|| (state == State::Enabled).then(Manifest::default))
        else {
            return;
        };
        if manifest.is_theme() {
            return;
        }
        self.taken.insert(full.clone());
        self.addons.push(Addon {
            name: manifest
                .name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| module.name.clone()),
            version: manifest.version,
            author: manifest.maintainer.as_deref().and_then(clean_author),
            description: manifest.tagline,
            category: None,
            kind: Kind::Extension,
            origin,
            state,
            repo: Some(repo.name.clone()).filter(|name| !name.is_empty()),
            path: Some(absolute(module.path)),
            module: full,
        });
    }

    /// Appends the enabled modules that were not found and returns the list.
    fn finish(mut self, repos: &[Repo]) -> Vec<Addon> {
        for module in self.enabled {
            if !self.taken.insert(module.clone()) {
                continue;
            }
            let extension = module
                .strip_prefix(EXTENSION_PACKAGE)
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|rest| rest.split_once('.'));
            let (kind, name, repo) = match extension {
                Some((repo_module, id)) => (
                    Kind::Extension,
                    id.to_owned(),
                    repos
                        .iter()
                        .find(|r| r.module == repo_module)
                        .map(|r| r.name.clone()),
                ),
                None => (Kind::Legacy, module.clone(), None),
            };
            self.addons.push(Addon {
                module: module.clone(),
                name,
                version: None,
                author: None,
                description: None,
                category: None,
                kind,
                origin: Origin::User,
                state: State::Missing,
                repo,
                path: None,
            });
        }
        self.addons
    }
}

/// `path` made absolute against the working directory without touching the file system.
fn absolute(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

/// Author text without e-mail addresses in angle brackets: `Jane Doe <jane@example.org>` becomes `Jane Doe`.
fn clean_author(text: &str) -> Option<String> {
    let mut plain = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let joined = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",");
    let cleaned = joined.trim_matches(|c: char| c == ',' || c.is_whitespace());
    // An author given only as an address keeps it rather than showing nothing.
    let text = if cleaned.is_empty() {
        text.trim()
    } else {
        cleaned
    };
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{BlendLayout, PrefsSpec, RepoSpec, put, temp_dir, userpref_blend};

    fn addon_source(name: &str, version: &str, author: &str) -> String {
        format!(
            "\"\"\"Docs.\"\"\"\n\nbl_info = {{\n    \"name\": \"{name}\",\n    \"author\": \"{author}\",\n    \"version\": {version},\n    \"category\": \"Test\",\n}}\n\nimport bpy\n"
        )
    }

    fn manifest(name: &str, kind: &str) -> String {
        format!(
            "schema_version = \"1.0.0\"\nid = \"x\"\nname = \"{name}\"\nversion = \"1.0.0\"\ntagline = \"Does things\"\nmaintainer = \"Dev <dev@example.org>\"\ntype = \"{kind}\"\nblender_version_min = \"4.2.0\"\n"
        )
    }

    fn find<'a>(report: &'a Report, module: &str) -> &'a Addon {
        report
            .addons
            .iter()
            .find(|a| a.module == module)
            .unwrap_or_else(|| panic!("{module} is not listed"))
    }

    fn listed(report: &Report, module: &str) -> bool {
        report.addons.iter().any(|a| a.module == module)
    }

    #[test]
    fn scans_a_modern_build_with_preferences() {
        let root = temp_dir("modern");
        let build = root.join("build/4.2");
        let user = root.join("user");
        let system = root.join("system");
        let custom = root.join("custom");
        let studio = root.join("studio");
        put(
            &build,
            "scripts/addons_core/cycles/__init__.py",
            addon_source("Cycles Render Engine", "(1, 0)", "Blender Foundation"),
        );
        put(
            &build,
            "scripts/addons_core/io_scene_fbx/__init__.py",
            addon_source("FBX format", "(5, 12, 3)", "Campbell Barton"),
        );
        put(&build, "scripts/addons_core/helper.py", "import os\n");
        put(
            &build,
            "scripts/addons_core/modules/inner.py",
            addon_source("Inner", "(1,)", "X"),
        );
        put(
            &build,
            "scripts/addons/ignored.py",
            addon_source("Ignored", "(1,)", "X"),
        );
        put(
            &user,
            "scripts/addons/my_tool.py",
            addon_source("My Tool", "(2, 1)", "Jane Doe <jane@example.org>"),
        );
        put(
            &user,
            "scripts/addons/cycles/__init__.py",
            addon_source("Shadow", "(9,)", "X"),
        );
        put(
            &user,
            "scripts/addons/.git/__init__.py",
            addon_source("Hidden", "(1,)", "X"),
        );
        put(&user, "scripts/addons/no_info.py", "import bpy\n");
        put(
            &custom,
            "addons/studio_tool/__init__.py",
            addon_source("Studio Tool", "\"0.3\"", "Studio"),
        );
        put(&user, "extensions/user_default/ext_one/__init__.py", "");
        put(
            &user,
            "extensions/user_default/ext_one/blender_manifest.toml",
            manifest("Ext One", "add-on"),
        );
        put(&user, "extensions/user_default/dark/__init__.py", "");
        put(
            &user,
            "extensions/user_default/dark/blender_manifest.toml",
            manifest("Dark", "theme"),
        );
        put(
            &user,
            "extensions/user_default/.blender_ext/index.json",
            "{}",
        );
        put(&user, "extensions/user_default/no_manifest/__init__.py", "");
        put(
            &user,
            "extensions/blender_org/node_wrangler/__init__.py",
            "",
        );
        put(
            &user,
            "extensions/blender_org/node_wrangler/blender_manifest.toml",
            manifest("Node Wrangler", "add-on"),
        );
        put(&studio, "studio_ext/__init__.py", "");
        put(
            &studio,
            "studio_ext/blender_manifest.toml",
            manifest("Studio Ext", "add-on"),
        );
        put(&system, "extensions/system/sys_ext/__init__.py", "");
        put(
            &system,
            "extensions/system/sys_ext/blender_manifest.toml",
            manifest("System Ext", "add-on"),
        );
        let custom_text = custom.display().to_string();
        let studio_text = studio.display().to_string();
        let repos = [
            RepoSpec {
                name: "extensions.blender.org",
                module: "blender_org",
                custom_dir: "",
                flag: 1 << 3,
                source: 0,
            },
            RepoSpec {
                name: "User Default",
                module: "user_default",
                custom_dir: "",
                flag: 0,
                source: 0,
            },
            RepoSpec {
                name: "Studio",
                module: "studio",
                custom_dir: &studio_text,
                flag: (1 << 2) | (1 << 1),
                source: 0,
            },
            RepoSpec {
                name: "System",
                module: "system",
                custom_dir: "",
                flag: 0,
                source: 1,
            },
        ];
        let prefs = userpref_blend(
            BlendLayout::V0_LE64,
            &PrefsSpec {
                enabled: &[
                    "cycles",
                    "my_tool",
                    "no_info",
                    "bl_ext.user_default.ext_one",
                    "bl_ext.blender_org.gone",
                    "removed_addon",
                    "cycles",
                ],
                script_dirs: Some(&[&custom_text]),
                pythondir: "",
                repos: Some(&repos),
            },
        );
        put(&user, "config/userpref.blend", prefs);

        let report = scan(&ScanRequest {
            version: Version::new(4, 2, 3),
            resources_dir: build.clone(),
            user_dir: Some(user.clone()),
            system_dir: Some(system.clone()),
        });

        assert_eq!(report.prefs, PrefsState::Loaded);
        assert_eq!(report.prefs_path, Some(user.join("config/userpref.blend")));
        let cycles = find(&report, "cycles");
        assert_eq!(cycles.name, "Cycles Render Engine");
        assert_eq!(cycles.origin, Origin::Bundled);
        assert_eq!(cycles.state, State::Enabled);
        assert_eq!(
            cycles.path.as_deref(),
            Some(build.join("scripts/addons_core/cycles").as_path())
        );
        let fbx = find(&report, "io_scene_fbx");
        assert_eq!(fbx.version.as_deref(), Some("5.12.3"));
        assert_eq!(fbx.state, State::Disabled);
        let tool = find(&report, "my_tool");
        assert_eq!(tool.author.as_deref(), Some("Jane Doe"));
        assert_eq!(tool.category.as_deref(), Some("Test"));
        assert_eq!(
            (tool.origin, tool.state, tool.kind),
            (Origin::User, State::Enabled, Kind::Legacy)
        );
        assert_eq!(
            tool.path.as_deref(),
            Some(user.join("scripts/addons/my_tool.py").as_path())
        );
        let no_info = find(&report, "no_info");
        assert_eq!(
            (no_info.name.as_str(), no_info.version.as_deref()),
            ("no_info", None)
        );
        assert_eq!(find(&report, "studio_tool").version.as_deref(), Some("0.3"));
        let ext = find(&report, "bl_ext.user_default.ext_one");
        assert_eq!(ext.name, "Ext One");
        assert_eq!(ext.author.as_deref(), Some("Dev"));
        assert_eq!(ext.description.as_deref(), Some("Does things"));
        assert_eq!(ext.repo.as_deref(), Some("User Default"));
        assert_eq!((ext.kind, ext.state), (Kind::Extension, State::Enabled));
        let wrangler = find(&report, "bl_ext.blender_org.node_wrangler");
        assert_eq!(wrangler.state, State::Disabled);
        let system_ext = find(&report, "bl_ext.system.sys_ext");
        assert_eq!(system_ext.origin, Origin::System);
        let gone = find(&report, "bl_ext.blender_org.gone");
        assert_eq!(
            (gone.name.as_str(), gone.kind, gone.state),
            ("gone", Kind::Extension, State::Missing)
        );
        assert_eq!(gone.repo.as_deref(), Some("extensions.blender.org"));
        assert_eq!(gone.path, None);
        let removed = find(&report, "removed_addon");
        assert_eq!(
            (removed.kind, removed.state),
            (Kind::Legacy, State::Missing)
        );
        for hidden in [
            "helper",
            "inner",
            "ignored",
            ".git",
            "bl_ext.user_default.dark",
            "bl_ext.user_default.no_manifest",
            "bl_ext.studio.studio_ext",
        ] {
            assert!(!listed(&report, hidden), "{hidden} must not be listed");
        }
        assert_eq!(
            report
                .addons
                .iter()
                .filter(|a| a.module == "cycles")
                .count(),
            1
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scans_an_older_build_without_preferences() {
        let root = temp_dir("legacy");
        let build = root.join("build/4.1");
        let user = root.join("user");
        put(
            &build,
            "scripts/addons/bundled.py",
            addon_source("Bundled", "(1, 0)", "A"),
        );
        put(
            &build,
            "scripts/addons_contrib/contrib.py",
            addon_source("Contrib", "(1, 0)", "B"),
        );
        put(
            &build,
            "scripts/addons_core/core.py",
            addon_source("Core", "(1, 0)", "C"),
        );
        put(
            &user,
            "scripts/addons_contrib/mine.py",
            addon_source("Mine", "(0, 1)", "D"),
        );
        put(&user, "extensions/user_default/ext/__init__.py", "");
        put(
            &user,
            "extensions/user_default/ext/blender_manifest.toml",
            manifest("Ext", "add-on"),
        );

        let report = scan(&ScanRequest {
            version: Version::new(4, 1, 1),
            resources_dir: build,
            user_dir: Some(user),
            system_dir: None,
        });

        assert_eq!(report.prefs, PrefsState::Missing);
        assert_eq!(find(&report, "bundled").origin, Origin::Bundled);
        assert_eq!(find(&report, "contrib").origin, Origin::Bundled);
        assert_eq!(find(&report, "mine").origin, Origin::User);
        assert!(report.addons.iter().all(|a| a.state == State::Disabled));
        assert!(!listed(&report, "core"));
        assert!(!listed(&report, "bl_ext.user_default.ext"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unreadable_preferences_fall_back_to_the_default_repositories() {
        let root = temp_dir("unreadable");
        let user = root.join("user");
        put(&user, "config/userpref.blend", "not a blend file");
        put(&user, "extensions/user_default/ext/__init__.py", "");
        put(
            &user,
            "extensions/user_default/ext/blender_manifest.toml",
            manifest("Ext", "add-on"),
        );

        let report = scan(&ScanRequest {
            version: Version::new(5, 0, 0),
            resources_dir: root.join("build/5.0"),
            user_dir: Some(user),
            system_dir: None,
        });

        assert!(matches!(report.prefs, PrefsState::Unreadable(_)));
        assert_eq!(
            find(&report, "bl_ext.user_default.ext").state,
            State::Disabled
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn preferences_older_than_extensions_use_the_default_repositories() {
        let root = temp_dir("old-prefs");
        let user = root.join("user");
        let prefs = userpref_blend(
            BlendLayout {
                version: 401,
                ..BlendLayout::V0_LE64
            },
            &PrefsSpec {
                enabled: &["bl_ext.user_default.ext"],
                script_dirs: Some(&[]),
                ..PrefsSpec::default()
            },
        );
        put(&user, "config/userpref.blend", prefs);
        put(&user, "extensions/user_default/ext/__init__.py", "");
        put(
            &user,
            "extensions/user_default/ext/blender_manifest.toml",
            manifest("Ext", "add-on"),
        );

        let report = scan(&ScanRequest {
            version: Version::new(4, 2, 0),
            resources_dir: root.join("build/4.2"),
            user_dir: Some(user),
            system_dir: None,
        });

        assert_eq!(report.prefs, PrefsState::Loaded);
        assert_eq!(
            find(&report, "bl_ext.user_default.ext").state,
            State::Enabled
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn authors_lose_their_addresses() {
        assert_eq!(
            clean_author("Jane Doe <jane@example.org>").as_deref(),
            Some("Jane Doe")
        );
        assert_eq!(clean_author("A <a@x>, B <b@y>").as_deref(), Some("A, B"));
        assert_eq!(
            clean_author("  Studio  Name ").as_deref(),
            Some("Studio Name")
        );
        assert_eq!(
            clean_author("<only@example.org>").as_deref(),
            Some("<only@example.org>")
        );
        assert_eq!(clean_author("   "), None);
    }
}
