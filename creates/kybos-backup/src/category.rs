//! Parts of a Blender user folder that a profile can carry.

use serde::{Deserialize, Serialize};

/// A part of the Blender user configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// `config/userpref.blend`: preferences, keymap and add-on activation.
    Preferences,
    /// `config/startup.blend`: the default scene and workspace layout.
    Startup,
    /// Bookmarks, recent files and recent searches.
    Bookmarks,
    /// Legacy add-ons and Python modules in `scripts/`.
    Addons,
    /// Extensions installed from repositories (Blender 4.2 and later).
    Extensions,
    /// Interface themes in `scripts/presets/interface_theme`.
    Themes,
    /// Every other preset in `scripts/presets`.
    Presets,
    /// Scripts in `scripts/startup` that run when Blender starts.
    StartupScripts,
    /// Studio lights, HDRIs and MatCaps in `datafiles/studiolights`.
    StudioLights,
    /// Kybos settings: launch options, favourites and the preferred build.
    Launcher,
}

/// Where a category's files live, relative to the Blender user folder.
pub(crate) enum Rule {
    /// A single file.
    File(&'static str),
    /// A folder and everything inside it, except the named top-level children.
    Dir {
        path: &'static str,
        exclude: &'static [&'static str],
    },
}

impl Category {
    /// Every category in display order.
    pub const ALL: [Self; 10] = [
        Self::Preferences,
        Self::Startup,
        Self::Themes,
        Self::Addons,
        Self::Extensions,
        Self::Presets,
        Self::StartupScripts,
        Self::StudioLights,
        Self::Bookmarks,
        Self::Launcher,
    ];

    /// Returns `true` if the category's files live in the Blender user folder; [`Category::Launcher`] is stored as `launcher.json` instead.
    #[must_use]
    pub const fn is_file_based(self) -> bool {
        !matches!(self, Self::Launcher)
    }

    pub(crate) const fn rules(self) -> &'static [Rule] {
        match self {
            Self::Preferences => &[Rule::File("config/userpref.blend")],
            Self::Startup => &[Rule::File("config/startup.blend")],
            Self::Bookmarks => &[
                Rule::File("config/bookmarks.txt"),
                Rule::File("config/recent-files.txt"),
                Rule::File("config/recent-searches.txt"),
            ],
            Self::Addons => &[
                Rule::Dir {
                    path: "scripts/addons",
                    exclude: &[],
                },
                Rule::Dir {
                    path: "scripts/addons_contrib",
                    exclude: &[],
                },
                Rule::Dir {
                    path: "scripts/modules",
                    exclude: &[],
                },
            ],
            // `.cache` holds downloaded listings and `.local` holds platform-specific Python wheels that Blender reinstalls from the extension manifests.
            Self::Extensions => &[Rule::Dir {
                path: "extensions",
                exclude: &[".cache", ".local"],
            }],
            Self::Themes => &[Rule::Dir {
                path: "scripts/presets/interface_theme",
                exclude: &[],
            }],
            Self::Presets => &[Rule::Dir {
                path: "scripts/presets",
                exclude: &["interface_theme"],
            }],
            Self::StartupScripts => &[Rule::Dir {
                path: "scripts/startup",
                exclude: &[],
            }],
            Self::StudioLights => &[Rule::Dir {
                path: "datafiles/studiolights",
                exclude: &[],
            }],
            Self::Launcher => &[],
        }
    }
}

/// Names skipped at any depth: Python byte-code caches, which Blender rebuilds.
pub(crate) fn is_ignored(name: &str) -> bool {
    name == "__pycache__" || name.ends_with(".pyc")
}
