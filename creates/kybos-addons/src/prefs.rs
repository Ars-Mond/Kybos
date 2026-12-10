//! The add-on settings stored in Blender's `userpref.blend`: enabled modules, script directories and extension repositories.

use std::fs;
use std::path::{Path, PathBuf};

use crate::blend::{BlendFile, StructRef};
use crate::error::BlendError;

/// `bUserExtensionRepo.flag`: the repository is turned off and its extensions are not loaded.
const REPO_DISABLED: u64 = 1 << 1;
/// `bUserExtensionRepo.flag`: the repository lives in `custom_dirpath` instead of the default folder.
const REPO_USE_CUSTOM_DIRECTORY: u64 = 1 << 2;
/// `bUserExtensionRepo.flag`: the repository syncs with a remote server, which always makes it a user repository.
const REPO_USE_REMOTE_URL: u64 = 1 << 3;
/// `bUserExtensionRepo.source` of a repository in the system extensions folder.
const REPO_SOURCE_SYSTEM: u64 = 1;

/// What Kybos reads from `userpref.blend`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Preferences {
    /// Blender version that wrote the file, e.g. `402` for 4.2.
    pub file_version: u32,
    /// Modules of the enabled add-ons in the order Blender stores them, e.g. `node_wrangler` or `bl_ext.blender_org.tool`.
    pub enabled: Vec<String>,
    /// Script directories from the File Paths preferences; each may hold an `addons` folder.
    pub script_dirs: Vec<PathBuf>,
    /// Extension repositories, or `None` when the file predates them.
    pub repos: Option<Vec<Repo>>,
}

/// An extension repository from the preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repo {
    /// Name shown in Blender.
    pub name: String,
    /// Package name: the repository's extensions are imported as `bl_ext.<module>.<id>`.
    pub module: String,
    /// `false` when the user turned the repository off.
    pub enabled: bool,
    /// Where the repository's folder is.
    pub location: RepoLocation,
}

/// Where an extension repository keeps its packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RepoLocation {
    /// A folder the user chose.
    Custom(PathBuf),
    /// `<user folder>/extensions/<module>`.
    User,
    /// `<system extensions folder>/<module>`.
    System,
}

/// Reads the add-on settings from a `userpref.blend` file.
///
/// # Errors
///
/// Returns [`BlendError::Io`] if the file cannot be read, [`BlendError::NoPreferences`] if it has no `USER` block and the parse errors of [`BlendFile::parse`].
pub(crate) fn read_preferences(path: &Path) -> Result<Preferences, BlendError> {
    let data = fs::read(path).map_err(|source| BlendError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse_preferences(data)
}

fn parse_preferences(data: Vec<u8>) -> Result<Preferences, BlendError> {
    let file = BlendFile::parse(data)?;
    let user = file
        .first_struct(*b"USER")
        .ok_or(BlendError::NoPreferences)?;
    let enabled = user
        .list("addons")
        .iter()
        .filter_map(|addon| addon.string("module"))
        .filter(|module| !module.is_empty())
        .collect();
    let script_dirs = if user.has("script_directories") {
        user.list("script_directories")
            .iter()
            .filter_map(|dir| dir.string("dir_path"))
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .collect()
    } else {
        // Before Blender 3.6 there was one script directory. Newer files keep the old member under its stored name, but Blender only reads the list then.
        ["pythondir", "pythondir_legacy"]
            .into_iter()
            .find_map(|member| user.string(member))
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .collect()
    };
    let repos = user.has("extension_repos").then(|| {
        user.list("extension_repos")
            .iter()
            .filter_map(read_repo)
            .collect()
    });
    Ok(Preferences {
        file_version: file.version(),
        enabled,
        script_dirs,
        repos,
    })
}

/// Reads one `bUserExtensionRepo`, resolving its folder the way `BKE_preferences_extension_repo_dirpath_get` does.
fn read_repo(repo: &StructRef<'_>) -> Option<Repo> {
    let module = repo.string("module").filter(|m| !m.is_empty())?;
    let flag = repo.uint("flag").unwrap_or(0);
    let source = repo.uint("source").unwrap_or(0);
    let location = if flag & REPO_USE_CUSTOM_DIRECTORY != 0 {
        RepoLocation::Custom(PathBuf::from(
            repo.string("custom_dirpath").unwrap_or_default(),
        ))
    } else if source == REPO_SOURCE_SYSTEM && flag & REPO_USE_REMOTE_URL == 0 {
        RepoLocation::System
    } else {
        RepoLocation::User
    };
    Some(Repo {
        name: repo.string("name").unwrap_or_default(),
        module,
        enabled: flag & REPO_DISABLED == 0,
        location,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{BlendLayout, PrefsSpec, RepoSpec, userpref_blend};

    #[test]
    fn reads_enabled_add_ons_script_directories_and_repositories() {
        let repos = [
            RepoSpec {
                name: "extensions.blender.org",
                module: "blender_org",
                custom_dir: "",
                flag: 1 << 3,
                source: 0,
            },
            RepoSpec {
                name: "Studio",
                module: "studio",
                custom_dir: "D:/studio/extensions",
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
        let data = userpref_blend(
            BlendLayout::V0_LE64,
            &PrefsSpec {
                enabled: &["cycles", "bl_ext.blender_org.node_wrangler"],
                script_dirs: Some(&["D:/scripts", ""]),
                pythondir: "D:/stale",
                repos: Some(&repos),
            },
        );
        let prefs = parse_preferences(data).unwrap();
        assert_eq!(prefs.file_version, 402);
        assert_eq!(
            prefs.enabled,
            ["cycles", "bl_ext.blender_org.node_wrangler"]
        );
        assert_eq!(prefs.script_dirs, [PathBuf::from("D:/scripts")]);
        let repos = prefs.repos.unwrap();
        assert_eq!(
            repos,
            [
                Repo {
                    name: "extensions.blender.org".into(),
                    module: "blender_org".into(),
                    enabled: true,
                    location: RepoLocation::User,
                },
                Repo {
                    name: "Studio".into(),
                    module: "studio".into(),
                    enabled: false,
                    location: RepoLocation::Custom("D:/studio/extensions".into()),
                },
                Repo {
                    name: "System".into(),
                    module: "system".into(),
                    enabled: true,
                    location: RepoLocation::System,
                },
            ]
        );
    }

    #[test]
    fn old_files_use_the_single_script_directory_and_have_no_repositories() {
        let data = userpref_blend(
            BlendLayout::V0_BE32,
            &PrefsSpec {
                enabled: &["io_scene_fbx"],
                script_dirs: None,
                pythondir: "/home/me/scripts",
                repos: None,
            },
        );
        let prefs = parse_preferences(data).unwrap();
        assert_eq!(prefs.enabled, ["io_scene_fbx"]);
        assert_eq!(prefs.script_dirs, [PathBuf::from("/home/me/scripts")]);
        assert_eq!(prefs.repos, None);
    }

    #[test]
    fn a_remote_repository_is_always_a_user_repository() {
        let repos = [RepoSpec {
            name: "Remote",
            module: "remote",
            custom_dir: "",
            flag: 1 << 3,
            source: 1,
        }];
        let data = userpref_blend(
            BlendLayout::V1_LE64,
            &PrefsSpec {
                repos: Some(&repos),
                script_dirs: Some(&[]),
                ..PrefsSpec::default()
            },
        );
        let prefs = parse_preferences(data).unwrap();
        assert_eq!(prefs.file_version, 500);
        assert!(prefs.enabled.is_empty());
        assert_eq!(prefs.repos.unwrap()[0].location, RepoLocation::User);
    }

    #[test]
    fn a_missing_file_is_an_io_error() {
        let err = read_preferences(Path::new("no/such/userpref.blend")).unwrap_err();
        assert!(matches!(err, BlendError::Io { .. }));
    }
}
