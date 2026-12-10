//! Profiles page: export and import of Blender user configuration as Kybos profile archives.
//!
//! Kybos settings travel in the archive's `launcher.json` as a [`LauncherProfile`]. Builds are matched by version, because identifiers and folders differ between machines.

use std::collections::BTreeSet;
use std::path::PathBuf;

use egui::Ui;
use kybos_backup::{
    Category, CategorySummary, Conflict, ImportOptions, ProfileArchive, Source, open_archive,
};
use kybos_core::time::{format_date, format_utc, now_unix};
use kybos_core::{
    BuildId, InstalledBuild, LaunchOptions, Library, Os, Series, Settings, Target, UpdateSettings,
    Version,
};
use kybos_ui::tokens::space;
use kybos_ui::widgets::{self, Button, Strip};
use kybos_ui::{Icon, Palette, Tone, Type};
use serde::{Deserialize, Serialize};

use super::{Job, JobKind, KybosApp};
use crate::format::{self, error_chain, fill};
use crate::i18n::Strings;
use crate::services::{ExportJob, JobStage};

/// Kybos settings stored in a profile.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct LauncherProfile {
    /// Default launch options.
    pub default_launch: Option<LaunchOptions>,
    /// Series marked as LTS by the user.
    pub extra_lts: Vec<Series>,
    /// Update check settings.
    pub updates: Option<UpdateSettings>,
    /// Version of the preferred build.
    pub preferred: Option<Version>,
    /// Per-build settings.
    pub builds: Vec<BuildProfile>,
}

/// Settings of one build in a profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct BuildProfile {
    pub version: Version,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub launch: Option<LaunchOptions>,
}

/// Collects the Kybos settings to store in a profile.
pub(super) fn launcher_profile(settings: &Settings, library: &Library) -> LauncherProfile {
    LauncherProfile {
        default_launch: Some(settings.default_launch.clone()),
        extra_lts: settings.extra_lts.clone(),
        updates: Some(settings.updates.clone()),
        preferred: settings
            .preferred_build
            .as_ref()
            .and_then(|id| library.get(id))
            .map(|b| b.version),
        builds: library
            .builds
            .iter()
            .filter(|b| b.favorite || b.launch.is_some() || b.label.is_some())
            .map(|b| BuildProfile {
                version: b.version,
                label: b.label.clone(),
                favorite: b.favorite,
                launch: b.launch.clone(),
            })
            .collect(),
    }
}

/// Applies Kybos settings from a profile to builds of the host system with matching versions.
///
/// # Errors
///
/// Returns the parse error if `value` is not a [`LauncherProfile`].
pub(super) fn apply_launcher_profile(
    value: &serde_json::Value,
    settings: &mut Settings,
    library: &mut Library,
) -> Result<(), serde_json::Error> {
    let profile = LauncherProfile::deserialize(value)?;
    let host = Target::host().os;
    if let Some(launch) = profile.default_launch {
        settings.default_launch = launch;
    }
    for series in profile.extra_lts {
        if !settings.extra_lts.contains(&series) {
            settings.extra_lts.push(series);
        }
    }
    if let Some(updates) = profile.updates {
        settings.updates = updates;
    }
    for entry in &profile.builds {
        for build in library
            .builds
            .iter_mut()
            .filter(|b| b.version == entry.version && b.target.os == host)
        {
            build.label.clone_from(&entry.label);
            build.favorite = entry.favorite;
            build.launch.clone_from(&entry.launch);
        }
    }
    if let Some(version) = profile.preferred
        && let Some(build) = library
            .builds
            .iter()
            .find(|b| b.version == version && b.target.os == host)
    {
        settings.preferred_build = Some(build.id.clone());
    }
    Ok(())
}

/// State of the profiles page between frames.
pub(super) struct ProfilesView {
    export_source: Option<BuildId>,
    export_categories: BTreeSet<Category>,
    import: Option<ImportDraft>,
}

impl Default for ProfilesView {
    fn default() -> Self {
        Self {
            export_source: None,
            export_categories: Category::ALL.into_iter().collect(),
            import: None,
        }
    }
}

/// An opened archive waiting for the user's choices.
struct ImportDraft {
    archive: ProfileArchive,
    summary: Vec<CategorySummary>,
    categories: BTreeSet<Category>,
    conflict: Conflict,
    target: Option<BuildId>,
    backup: bool,
}

/// Translated name of a category.
fn category_name(t: &Strings, category: Category) -> &'static str {
    match category {
        Category::Preferences => t.category_preferences,
        Category::Startup => t.category_startup,
        Category::Bookmarks => t.category_bookmarks,
        Category::Addons => t.category_addons,
        Category::Extensions => t.category_extensions,
        Category::Themes => t.category_themes,
        Category::Presets => t.category_presets,
        Category::StartupScripts => t.category_startup_scripts,
        Category::StudioLights => t.category_studio_lights,
        Category::Launcher => t.category_launcher,
    }
}

impl KybosApp {
    pub(super) fn profiles_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        widgets::page_header(ui, t.profiles_title, t.profiles_description);
        ui.add_space(space::S8);
        let builds: Vec<InstalledBuild> = self
            .library
            .sorted()
            .into_iter()
            .filter(|b| b.is_present())
            .cloned()
            .collect();
        if self
            .profiles
            .export_source
            .as_ref()
            .is_none_or(|id| !builds.iter().any(|b| &b.id == id))
        {
            self.profiles.export_source = self
                .settings
                .preferred_build
                .clone()
                .filter(|id| builds.iter().any(|b| &b.id == id))
                .or_else(|| builds.first().map(|b| b.id.clone()));
        }
        self.export_section(ui, &builds);
        ui.add_space(space::S6);
        self.import_section(ui, &builds);
    }

    fn export_section(&mut self, ui: &mut Ui, builds: &[InstalledBuild]) {
        let t = self.t;
        let head = Strip {
            left: t.export_title,
            right: None,
            tone: Tone::Inverse,
        };
        let mut start = false;
        widgets::body(ui, Some(head), space::S5, |ui| {
            let p = Palette::of(ui);
            ui.label(Type::BodyS.rich(t.export_description).color(p.ink_2));
            ui.add_space(space::S3);
            if builds.is_empty() {
                ui.label(Type::Caption.rich(t.profiles_no_builds).color(p.ink_3));
                return;
            }
            widgets::field(ui, t.export_source, None, None, |ui| {
                build_combo(
                    ui,
                    "kybos-export-source",
                    builds,
                    &mut self.profiles.export_source,
                );
            });
            let user_dir = self
                .profiles
                .export_source
                .as_ref()
                .and_then(|id| builds.iter().find(|b| &b.id == id))
                .and_then(InstalledBuild::user_dir);
            if let Some(dir) = &user_dir {
                let exists = dir.is_dir();
                let text = fill(t.export_user_dir, &[("path", &dir.display().to_string())]);
                ui.label(Type::Caption.rich(text).color(if exists {
                    p.ink_3
                } else {
                    p.danger_ink
                }));
            }
            ui.add_space(space::S3);
            super::section_label(ui, t.profiles_categories);
            ui.add_space(space::S1);
            egui::Grid::new("kybos-export-categories")
                .num_columns(2)
                .spacing([space::S8, space::S2])
                .show(ui, |ui| {
                    for (index, category) in Category::ALL.into_iter().enumerate() {
                        let mut on = self.profiles.export_categories.contains(&category);
                        if widgets::checkbox(ui, &mut on, category_name(t, category)).changed() {
                            if on {
                                self.profiles.export_categories.insert(category);
                            } else {
                                self.profiles.export_categories.remove(&category);
                            }
                        }
                        if index % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(space::S4);
            let ready = user_dir.as_ref().is_some_and(|d| d.is_dir())
                && !self.profiles.export_categories.is_empty();
            if ui
                .add(
                    Button::primary(t.action_export)
                        .icon(Icon::Upload)
                        .enabled(ready),
                )
                .clicked()
            {
                start = true;
            }
        });
        if start {
            self.start_export(builds);
        }
    }

    fn start_export(&mut self, builds: &[InstalledBuild]) {
        let t = self.t;
        let Some(build) = self
            .profiles
            .export_source
            .as_ref()
            .and_then(|id| builds.iter().find(|b| &b.id == id))
        else {
            return;
        };
        let Some(user_dir) = build.user_dir() else {
            return;
        };
        let file_name = format!(
            "kybos-profile-{}-{}.zip",
            build.version,
            format_date(now_unix())
        );
        let Some(dest) = rfd::FileDialog::new()
            .set_title(t.dialog_export)
            .add_filter(t.filter_profile, &["zip"])
            .set_file_name(file_name)
            .save_file()
        else {
            return;
        };
        let categories: Vec<Category> = self.profiles.export_categories.iter().copied().collect();
        let launcher = categories
            .contains(&Category::Launcher)
            .then(|| serde_json::to_value(launcher_profile(&self.settings, &self.library)))
            .transpose()
            .unwrap_or_else(|err| {
                log::warn!("cannot serialise the Kybos settings: {err}");
                None
            });
        let job = self.services.export(ExportJob {
            user_dir,
            categories,
            source: Source {
                blender_version: Some(build.version.to_string()),
                series: Some(build.series()),
                os: Os::host(),
            },
            launcher,
            dest,
        });
        self.jobs.push(Job {
            id: job,
            kind: JobKind::Export,
            title: fill(t.job_export, &[("name", &build.display_name())]),
            stage: JobStage::Preparing,
            fraction: None,
            cancel: None,
        });
    }

    fn import_section(&mut self, ui: &mut Ui, builds: &[InstalledBuild]) {
        let t = self.t;
        let head = Strip {
            left: t.import_title,
            right: None,
            tone: Tone::Inverse,
        };
        let mut choose = false;
        let mut start = false;
        let mut discard = false;
        widgets::body(ui, Some(head), space::S5, |ui| {
            let p = Palette::of(ui);
            ui.label(Type::BodyS.rich(t.import_description).color(p.ink_2));
            ui.add_space(space::S3);
            let Some(draft) = &mut self.profiles.import else {
                if ui
                    .add(Button::new(t.action_choose_archive).icon(Icon::File))
                    .clicked()
                {
                    choose = true;
                }
                return;
            };
            let manifest = &draft.archive.manifest;
            ui.label(
                Type::HeadingS
                    .rich(
                        draft
                            .archive
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                    .color(p.ink),
            );
            let source = fill(
                t.import_source,
                &[
                    (
                        "version",
                        manifest.source.blender_version.as_deref().unwrap_or("?"),
                    ),
                    ("os", manifest.source.os.slug()),
                    ("date", &format_utc(manifest.created_at)),
                ],
            );
            ui.label(Type::Label.rich(source).color(p.ink_3));
            ui.add_space(space::S3);
            super::section_label(ui, t.profiles_categories);
            ui.add_space(space::S1);
            egui::Grid::new("kybos-import-categories")
                .num_columns(2)
                .spacing([space::S8, space::S2])
                .show(ui, |ui| {
                    for item in &draft.summary {
                        let mut on = draft.categories.contains(&item.category);
                        if widgets::checkbox(ui, &mut on, category_name(t, item.category)).changed()
                        {
                            if on {
                                draft.categories.insert(item.category);
                            } else {
                                draft.categories.remove(&item.category);
                            }
                        }
                        let facts = if item.category == Category::Launcher {
                            String::new()
                        } else {
                            fill(
                                t.import_files,
                                &[
                                    ("count", &item.files.to_string()),
                                    ("size", &format::bytes(item.bytes)),
                                ],
                            )
                        };
                        ui.label(Type::Data.rich(facts).color(p.ink_3));
                        ui.end_row();
                    }
                });
            ui.add_space(space::S3);
            widgets::field(ui, t.import_target, None, None, |ui| {
                build_combo(ui, "kybos-import-target", builds, &mut draft.target);
            });
            ui.add_space(space::S2);
            widgets::field(ui, t.import_conflict, None, None, |ui| {
                widgets::segmented(
                    ui,
                    &mut draft.conflict,
                    &[
                        (Conflict::Overwrite, t.conflict_overwrite),
                        (Conflict::Skip, t.conflict_skip),
                    ],
                );
            });
            ui.add_space(space::S2);
            widgets::checkbox(ui, &mut draft.backup, t.import_backup);
            let target_running = draft
                .target
                .as_ref()
                .is_some_and(|id| self.running.iter().any(|r| &r.build == id));
            if target_running {
                ui.add_space(space::S3);
                widgets::banner(ui, Tone::Warning, t.import_running_warning, None);
            }
            ui.add_space(space::S4);
            ui.horizontal(|ui| {
                let ready = draft.target.is_some() && !draft.categories.is_empty();
                if ui
                    .add(
                        Button::new(t.action_import)
                            .icon(Icon::Download)
                            .enabled(ready),
                    )
                    .clicked()
                {
                    start = true;
                }
                if ui.add(Button::ghost(t.action_discard)).clicked() {
                    discard = true;
                }
            });
        });
        if choose {
            self.choose_archive(builds);
        }
        if discard {
            self.profiles.import = None;
        }
        if start {
            self.start_import(builds);
        }
    }

    fn choose_archive(&mut self, builds: &[InstalledBuild]) {
        let t = self.t;
        let Some(path) = rfd::FileDialog::new()
            .set_title(t.dialog_import)
            .add_filter(t.filter_profile, &["zip"])
            .pick_file()
        else {
            return;
        };
        match open_archive(&path) {
            Ok(archive) => {
                let mut summary = archive.manifest.summary();
                if archive.launcher.is_some()
                    && !summary.iter().any(|s| s.category == Category::Launcher)
                {
                    summary.push(CategorySummary {
                        category: Category::Launcher,
                        files: 0,
                        bytes: 0,
                    });
                }
                let categories = summary.iter().map(|s| s.category).collect();
                let target = self
                    .settings
                    .preferred_build
                    .clone()
                    .filter(|id| builds.iter().any(|b| &b.id == id))
                    .or_else(|| builds.first().map(|b| b.id.clone()));
                self.profiles.import = Some(ImportDraft {
                    archive,
                    summary,
                    categories,
                    conflict: Conflict::Overwrite,
                    target,
                    backup: true,
                });
            }
            Err(err) => {
                let text = fill(t.toast_archive_invalid, &[("error", &error_chain(&err))]);
                self.toast(Tone::Danger, text);
            }
        }
    }

    fn start_import(&mut self, builds: &[InstalledBuild]) {
        let t = self.t;
        let Some(draft) = self.profiles.import.take() else {
            return;
        };
        let Some(build) = draft
            .target
            .as_ref()
            .and_then(|id| builds.iter().find(|b| &b.id == id))
        else {
            self.profiles.import = Some(draft);
            return;
        };
        let Some(user_dir) = build.user_dir() else {
            self.toast(Tone::Danger, t.toast_no_user_dir);
            self.profiles.import = Some(draft);
            return;
        };
        let backup_to = draft
            .backup
            .then(|| backup_path(&self.dirs.data, build.version));
        let apply_launcher = draft.categories.contains(&Category::Launcher);
        let options = ImportOptions {
            categories: draft.categories.iter().copied().collect(),
            conflict: draft.conflict,
            backup_to,
        };
        let job = self.services.import(draft.archive, user_dir, options);
        self.jobs.push(Job {
            id: job,
            kind: JobKind::Import { apply_launcher },
            title: fill(t.job_import, &[("name", &build.display_name())]),
            stage: JobStage::Preparing,
            fraction: None,
            cancel: None,
        });
    }
}

/// Where the files replaced by an import are saved: `<data>/backups/before-import-<version>-<time>.zip`.
fn backup_path(data_dir: &std::path::Path, version: Version) -> PathBuf {
    data_dir
        .join("backups")
        .join(format!("before-import-{version}-{}.zip", now_unix()))
}

/// A drop-down of installed builds.
pub(super) fn build_combo(
    ui: &mut Ui,
    id: &str,
    builds: &[InstalledBuild],
    selected: &mut Option<BuildId>,
) {
    let current = selected
        .as_ref()
        .and_then(|id| builds.iter().find(|b| &b.id == id))
        .map(InstalledBuild::display_name)
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(id)
        .width(320.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for build in builds {
                let label = format!("{}  ·  {}", build.display_name(), build.target);
                ui.selectable_value(selected, Some(build.id.clone()), label);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kybos_core::library::DetectedBuild;
    use kybos_core::{Arch, BuildSource};

    fn library_with(version: Version) -> Library {
        let mut library = Library::default();
        library.add_detected(DetectedBuild {
            version,
            target: Target {
                os: Os::host(),
                arch: Arch::X64,
            },
            path: PathBuf::from("builds/a"),
            source: BuildSource::Imported,
            installed_at: 0,
        });
        library
    }

    #[test]
    fn launcher_profile_round_trips_by_version() {
        let version = Version::new(4, 2, 3);
        let mut source_library = library_with(version);
        let id = source_library.builds[0].id.clone();
        source_library.builds[0].favorite = true;
        source_library.builds[0].label = Some("Studio".to_owned());
        let source_settings = Settings {
            preferred_build: Some(id),
            default_launch: LaunchOptions {
                debug: true,
                ..LaunchOptions::default()
            },
            extra_lts: vec![Series { major: 4, minor: 1 }],
            ..Settings::default()
        };

        let value =
            serde_json::to_value(launcher_profile(&source_settings, &source_library)).unwrap();

        let mut library = library_with(version);
        let mut settings = Settings::default();
        apply_launcher_profile(&value, &mut settings, &mut library).unwrap();
        assert!(library.builds[0].favorite);
        assert_eq!(library.builds[0].label.as_deref(), Some("Studio"));
        assert_eq!(
            settings.preferred_build.as_ref(),
            Some(&library.builds[0].id)
        );
        assert!(settings.default_launch.debug);
        assert_eq!(settings.extra_lts, vec![Series { major: 4, minor: 1 }]);
    }

    #[test]
    fn invalid_launcher_profile_is_rejected() {
        let mut settings = Settings::default();
        let mut library = Library::default();
        let value = serde_json::json!({ "builds": 5 });
        assert!(apply_launcher_profile(&value, &mut settings, &mut library).is_err());
    }
}
