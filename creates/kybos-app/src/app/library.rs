//! Library page: installed builds, available patch updates and per-build actions.

use egui::{Align, Id, Layout, Ui, vec2};
use kybos_core::lts::is_lts;
use kybos_core::time::format_utc;
use kybos_core::{BuildId, BuildSource, InstalledBuild};
use kybos_ui::tokens::{size, space};
use kybos_ui::widgets::{self, Button, ControlSize, IconButton, Strip, Variant};
use kybos_ui::{Icon, Palette, Tone, Type};

use super::{Action, JobKind, KybosApp, Page, separator};
use crate::format::fill;
use crate::i18n::Strings;

/// State of the library page between frames.
#[derive(Default)]
pub(super) struct LibraryView {
    /// Open removal dialog.
    remove: Option<RemoveDialog>,
    /// Build being renamed and the edited label.
    rename: Option<(BuildId, String)>,
}

struct RemoveDialog {
    id: BuildId,
    name: String,
    delete_files: bool,
}

/// Width an icon button of a build row takes with the gap after it.
const ROW_ICON_STEP: f32 = size::CONTROL_M + space::S1;

/// Narrowest text column of a build row: room for a few words of the name.
const ROW_MIN_TEXT_WIDTH: f32 = 160.0;

/// Gap between the items of the line under a build's name.
const META_GAP: f32 = space::S1 + 2.0;

/// How the actions of the build rows fit beside their text.
///
/// Every row of the list uses the same arrangement, so the actions stay in columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowActions {
    /// A labelled launch button, then favourite, default build and every [`RowAction`] as icons.
    Labelled,
    /// The same actions with the launch button as an icon too.
    Icons,
    /// Launch, favourite and default build as icons; the [`RowAction`]s in a menu behind a "more" button.
    Menu,
}

impl RowActions {
    /// The fullest arrangement that leaves at least `text` points for the text of a row whose text and actions share `room` points; `launch` is the width of the labelled launch button.
    ///
    /// Falls back to [`RowActions::Menu`] when no arrangement leaves that much.
    fn fit(room: f32, launch: f32, text: f32) -> Self {
        [Self::Labelled, Self::Icons]
            .into_iter()
            .find(|actions| room - actions.width(launch) >= text)
            .unwrap_or(Self::Menu)
    }

    /// Width of the actions and the gap before the launch button; `launch` is the width of the labelled launch button.
    fn width(self, launch: f32) -> f32 {
        // Favourite and default build, then the five row actions or the "more" button.
        let (icons, launch) = match self {
            Self::Labelled => (7.0, launch),
            Self::Icons => (7.0, size::CONTROL_M),
            Self::Menu => (3.0, size::CONTROL_M),
        };
        icons * ROW_ICON_STEP + space::S2 + launch
    }
}

/// An action of a build row that goes into the "more" menu when the row is narrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowAction {
    LaunchOptions,
    OpenFolder,
    Rename,
    Move,
    Remove,
}

impl RowAction {
    /// The actions in menu order. As icons they are drawn in reverse, so removal stays at the end of the row.
    const ALL: [Self; 5] = [
        Self::LaunchOptions,
        Self::OpenFolder,
        Self::Rename,
        Self::Move,
        Self::Remove,
    ];

    const fn icon(self) -> Icon {
        match self {
            Self::LaunchOptions => Icon::Settings,
            Self::OpenFolder => Icon::Folder,
            Self::Rename => Icon::Edit,
            Self::Move => Icon::ArrowUpRight,
            Self::Remove => Icon::Trash,
        }
    }

    const fn label(self, t: &Strings) -> &'static str {
        match self {
            Self::LaunchOptions => t.action_launch_options,
            Self::OpenFolder => t.action_open_folder,
            Self::Rename => t.action_rename,
            Self::Move => t.action_move,
            Self::Remove => t.action_remove,
        }
    }
}

/// One item of the line under a build's name.
enum Meta {
    /// The version, shown when the build has a custom name.
    Version(String),
    /// The platform the build is made for.
    Target(String),
    /// A status badge.
    Badge(String, Tone),
}

impl Meta {
    /// Width the item takes in `ui`.
    fn width(&self, ui: &Ui) -> f32 {
        match self {
            Self::Version(text) => widgets::text_width(ui, Type::Data.rich(text)),
            Self::Target(text) => widgets::text_width(ui, Type::Label.rich(text)),
            Self::Badge(text, _) => widgets::badge_width(ui, text),
        }
    }

    fn show(&self, ui: &mut Ui, p: &Palette) {
        match self {
            Self::Version(text) => {
                ui.label(Type::Data.rich(text).color(p.ink_2));
            }
            Self::Target(text) => {
                ui.label(Type::Label.rich(text).color(p.ink_3));
            }
            Self::Badge(text, tone) => {
                widgets::badge(ui, text, *tone);
            }
        }
    }
}

/// Width of a line of `items` that does not wrap.
fn meta_width(ui: &Ui, items: &[Meta]) -> f32 {
    // Every item but the last is followed by a gap.
    let total: f32 = items.iter().map(|item| item.width(ui) + META_GAP).sum();
    (total - META_GAP).max(0.0)
}

/// The labelled launch button of a build row.
fn launch_button(t: &Strings) -> Button {
    Button::new(t.action_launch).icon(Icon::Play)
}

impl KybosApp {
    pub(super) fn library_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let has_builds = !self.library.builds.is_empty();
        if has_builds {
            self.library_header(ui);
        } else {
            widgets::page_header(ui, t.library_title, t.library_description);
        }
        ui.add_space(space::S8);
        self.updates_section(ui);
        if !has_builds {
            widgets::body(ui, None, space::S6, |ui| {
                widgets::empty_state(
                    ui,
                    Icon::Layers,
                    t.library_empty_title,
                    t.library_empty_text,
                    |ui| {
                        // The empty state centres each widget, so the actions are stacked instead of placed in a row.
                        if ui
                            .add(Button::primary(t.action_open_catalog).icon(Icon::Download))
                            .clicked()
                        {
                            self.actions.push(Action::Navigate(Page::Catalog));
                        }
                        ui.add_space(space::S2);
                        if ui
                            .add(Button::ghost(t.action_add_folder).icon(Icon::Folder))
                            .clicked()
                        {
                            self.actions.push(Action::AddFolder);
                        }
                    },
                );
            });
            return;
        }
        let count = self.library.builds.len().to_string();
        let right = fill(t.library_count, &[("count", &count)]);
        let head = Strip {
            left: t.library_installed,
            right: Some(&right),
            tone: Tone::Inverse,
        };
        let builds: Vec<InstalledBuild> = self.library.sorted().into_iter().cloned().collect();
        widgets::body(ui, Some(head), space::S4, |ui| self.build_rows(ui, &builds));
    }

    /// The page title with the scan, add folder and install actions; in a narrow window the add folder button and then the install button shrink to icons.
    fn library_header(&mut self, ui: &mut Ui) {
        let t = self.t;
        widgets::page_header_with_actions(
            ui,
            t.library_title,
            t.library_description,
            |ui, room| {
                let gap = ui.spacing().item_spacing.x;
                let install = Button::primary(t.action_install_build).icon(Icon::Download);
                let add_folder = Button::new(t.action_add_folder).icon(Icon::Folder);
                // The scan button is an icon in every arrangement.
                let rest = room - size::CONTROL_M - 2.0 * gap;
                let install_width = install.width(ui);
                let folder_labelled = add_folder.width(ui) + install_width <= rest;
                let install_labelled = size::CONTROL_M + install_width <= rest;
                let installed = if install_labelled {
                    ui.add(install)
                } else {
                    ui.add(
                        IconButton::new(Icon::Download, t.action_install_build)
                            .variant(Variant::Primary),
                    )
                };
                if installed.clicked() {
                    self.actions.push(Action::Navigate(Page::Catalog));
                }
                let added = if folder_labelled {
                    ui.add(add_folder)
                } else {
                    ui.add(
                        IconButton::new(Icon::Folder, t.action_add_folder)
                            .variant(Variant::Secondary),
                    )
                };
                if added.clicked() {
                    self.actions.push(Action::AddFolder);
                }
                let scan =
                    IconButton::new(Icon::Search, t.action_scan_library).variant(Variant::Ghost);
                if ui.add(scan).clicked() {
                    self.actions.push(Action::ScanLibrary);
                }
            },
        );
    }

    /// The rows of `builds` with separators between them, all with the same [`RowActions`]: the fullest one that keeps every row's badges on one line.
    fn build_rows(&mut self, ui: &mut Ui, builds: &[InstalledBuild]) {
        let metas: Vec<Vec<Meta>> = builds.iter().map(|build| self.row_meta(build)).collect();
        let text = metas
            .iter()
            .map(|meta| meta_width(ui, meta))
            .fold(ROW_MIN_TEXT_WIDTH, f32::max);
        let room = ui.available_width() - space::S4;
        let launch = launch_button(self.t).width(ui);
        let actions = RowActions::fit(room, launch, text);
        let text_width = (room - actions.width(launch)).max(0.0);
        for (index, (build, meta)) in builds.iter().zip(&metas).enumerate() {
            if index > 0 {
                ui.add_space(space::S2);
                separator(ui);
                ui.add_space(space::S2);
            }
            self.build_row(ui, build, meta, actions, text_width);
        }
    }

    /// The line under the name of `build`: its version when it is renamed, its platform and its badges.
    fn row_meta(&self, build: &InstalledBuild) -> Vec<Meta> {
        let t = self.t;
        let latest_patch = self
            .library
            .builds
            .iter()
            .filter(|b| b.series() == build.series())
            .map(|b| b.version.patch)
            .max();
        let mut items = Vec::new();
        if build.label.is_some() {
            items.push(Meta::Version(build.version.to_string()));
        }
        items.push(Meta::Target(build.target.to_string()));
        if is_lts(build.series(), latest_patch, &self.settings.extra_lts) {
            items.push(Meta::Badge("LTS".to_owned(), Tone::Info));
        }
        if self.settings.preferred_build.as_ref() == Some(&build.id) {
            items.push(Meta::Badge(t.badge_preferred.to_owned(), Tone::Inverse));
        }
        let running = self.running_count(&build.id);
        if running > 0 {
            let text = fill(t.badge_running, &[("count", &running.to_string())]);
            items.push(Meta::Badge(text, Tone::Success));
        }
        if !build.is_present() {
            items.push(Meta::Badge(t.badge_missing.to_owned(), Tone::Danger));
        }
        if matches!(build.source, BuildSource::Imported) {
            items.push(Meta::Badge(t.badge_external.to_owned(), Tone::Neutral));
        }
        items
    }

    fn updates_section(&mut self, ui: &mut Ui) {
        let t = self.t;
        let p = Palette::of(ui);
        if let Some(err) = &self.state.last_error
            && self.state.updates.is_empty()
        {
            let text = fill(t.updates_error, &[("error", err)]);
            if widgets::banner(ui, Tone::Warning, &text, Some(t.action_retry))
                .is_some_and(|r| r.clicked())
            {
                self.actions.push(Action::CheckUpdates);
            }
            ui.add_space(space::S6);
        }
        if self.state.updates.is_empty() {
            return;
        }
        let count = self.state.updates.len().to_string();
        let right = fill(t.updates_count, &[("count", &count)]);
        let head = Strip {
            left: t.updates_title,
            right: Some(&right),
            tone: Tone::Info,
        };
        let candidates = self.state.updates.clone();
        widgets::body(ui, Some(head), space::S4, |ui| {
            for candidate in &candidates {
                ui.horizontal(|ui| {
                    ui.label(
                        Type::HeadingS
                            .rich(format!("Blender {}", candidate.series))
                            .color(p.ink),
                    );
                    ui.label(
                        Type::Data
                            .rich(candidate.installed.to_string())
                            .color(p.ink_2),
                    );
                    // The font subsets have no arrow glyph, so the arrow is the icon.
                    kybos_ui::icons::show(ui, Icon::ArrowRight, size::ICON_S, p.ink_3);
                    ui.label(
                        Type::Data
                            .rich(candidate.available.to_string())
                            .color(p.ink),
                    );
                    if candidate.lts {
                        widgets::badge(ui, "LTS", Tone::Info);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.is_installing(candidate.available, candidate.artifact.target) {
                            widgets::badge(ui, t.badge_installing, Tone::Neutral);
                        } else {
                            let button = Button::new(t.action_install_update)
                                .icon(Icon::Download)
                                .size(ControlSize::Small);
                            if ui.add(button).clicked() {
                                self.actions.push(Action::InstallUpdate(candidate.clone()));
                            }
                        }
                    });
                });
            }
            if let Some(last) = self.state.last_check {
                ui.add_space(space::S1);
                let text = fill(t.updates_last_check, &[("time", &format_utc(last))]);
                ui.label(Type::Caption.rich(text).color(p.ink_3));
            }
        });
        ui.add_space(space::S6);
    }

    /// One build: its name, the line from [`Self::row_meta`] and its path in a column `text_width` points wide, then its actions arranged as `actions`.
    fn build_row(
        &mut self,
        ui: &mut Ui,
        build: &InstalledBuild,
        meta: &[Meta],
        actions: RowActions,
        text_width: f32,
    ) {
        let t = self.t;
        let p = Palette::of(ui);
        let present = build.is_present();
        let preferred = self.settings.preferred_build.as_ref() == Some(&build.id);
        let busy = self
            .jobs
            .iter()
            .any(|j| matches!(&j.kind, JobKind::Move(id) | JobKind::Delete(id) if id == &build.id));
        let can_launch = present && !busy;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                // Truncated labels take all the width they are given, so the text column gets only what the actions leave; otherwise the actions land past the row's edge or over the text.
                ui.set_max_width(text_width);
                ui.spacing_mut().item_spacing.y = space::S1;
                let renaming = self
                    .library_view
                    .rename
                    .as_ref()
                    .is_some_and(|(id, _)| id == &build.id);
                if renaming {
                    self.rename_field(ui, &build.id);
                } else {
                    ui.label(Type::HeadingS.rich(build.display_name()).color(if present {
                        p.ink
                    } else {
                        p.ink_3
                    }));
                }
                // The line wraps only when even the menu arrangement leaves it too little room.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = META_GAP;
                    for item in meta {
                        item.show(ui, p);
                    }
                });
                ui.add(
                    egui::Label::new(
                        Type::Caption
                            .rich(build.path.display().to_string())
                            .color(p.ink_3),
                    )
                    .truncate(),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = space::S1;
                let enabled = |action: RowAction| match action {
                    RowAction::LaunchOptions | RowAction::Rename => true,
                    RowAction::OpenFolder => build.path.is_dir(),
                    RowAction::Move => present && !busy,
                    RowAction::Remove => !busy,
                };
                let selected = |action: RowAction| {
                    action == RowAction::LaunchOptions && build.launch.is_some()
                };
                let mut chosen = None;
                if actions == RowActions::Menu {
                    let more =
                        ui.add(IconButton::new(Icon::More, t.action_more).variant(Variant::Ghost));
                    egui::Popup::menu(&more).show(|ui| {
                        for action in RowAction::ALL {
                            let item =
                                egui::Button::new(action.label(t)).selected(selected(action));
                            if ui.add_enabled(enabled(action), item).clicked() {
                                chosen = Some(action);
                            }
                        }
                    });
                } else {
                    for action in RowAction::ALL.into_iter().rev() {
                        let button = IconButton::new(action.icon(), action.label(t))
                            .variant(Variant::Ghost)
                            .enabled(enabled(action))
                            .selected(selected(action));
                        if ui.add(button).clicked() {
                            chosen = Some(action);
                        }
                    }
                }
                let prefer = IconButton::new(Icon::Flag, t.action_make_preferred)
                    .variant(Variant::Ghost)
                    .selected(preferred)
                    .enabled(present);
                if ui.add(prefer).clicked() && !preferred {
                    self.actions.push(Action::SetPreferred(build.id.clone()));
                }
                let favorite = IconButton::new(Icon::Bookmark, t.action_favorite)
                    .variant(Variant::Ghost)
                    .selected(build.favorite);
                if ui.add(favorite).clicked() {
                    self.actions.push(Action::ToggleFavorite(build.id.clone()));
                }
                ui.add_space(space::S2);
                let launched = if actions == RowActions::Labelled {
                    ui.add(launch_button(t).enabled(can_launch))
                } else {
                    let icon = IconButton::new(Icon::Play, t.action_launch)
                        .variant(Variant::Secondary)
                        .enabled(can_launch);
                    ui.add(icon)
                };
                if launched.clicked() {
                    self.actions.push(Action::Launch(build.id.clone()));
                }
                if let Some(action) = chosen {
                    self.row_action(build, action);
                }
            });
        });
    }

    /// Starts `action` for `build`.
    fn row_action(&mut self, build: &InstalledBuild, action: RowAction) {
        match action {
            RowAction::LaunchOptions => {
                self.actions
                    .push(Action::EditLaunch(Some(build.id.clone())));
            }
            RowAction::OpenFolder => self.actions.push(Action::OpenPath(build.path.clone())),
            RowAction::Rename => {
                self.library_view.rename =
                    Some((build.id.clone(), build.label.clone().unwrap_or_default()));
            }
            RowAction::Move => self.actions.push(Action::MoveBuild(build.id.clone())),
            RowAction::Remove => {
                self.library_view.remove = Some(RemoveDialog {
                    id: build.id.clone(),
                    name: build.display_name(),
                    delete_files: build.is_present()
                        && matches!(build.source, BuildSource::Downloaded { .. }),
                });
            }
        }
    }

    fn rename_field(&mut self, ui: &mut Ui, id: &BuildId) {
        let t = self.t;
        let mut finish = None;
        if let Some((_, label)) = &mut self.library_view.rename {
            // The text column of a narrow row can be narrower than the field, so the field shrinks to it and the buttons wrap under it.
            ui.horizontal_wrapped(|ui| {
                let response = ui.add_sized(
                    vec2(ui.available_width().min(260.0), 28.0),
                    egui::TextEdit::singleline(label).hint_text(t.rename_hint),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    finish = Some(true);
                }
                if ui
                    .add(Button::new(t.action_save).size(ControlSize::Small))
                    .clicked()
                {
                    finish = Some(true);
                }
                if ui
                    .add(Button::ghost(t.action_cancel).size(ControlSize::Small))
                    .clicked()
                {
                    finish = Some(false);
                }
            });
        }
        if let Some(save) = finish
            && let Some((_, label)) = self.library_view.rename.take()
            && save
        {
            self.actions.push(Action::Rename(id.clone(), label));
        }
    }

    pub(super) fn library_dialogs(&mut self, ctx: &egui::Context) {
        let t = self.t;
        let Some(dialog) = &mut self.library_view.remove else {
            return;
        };
        let p = Palette::of_ctx(ctx);
        let mut decision = None;
        let modal = egui::Modal::new(Id::unique("kybos-remove-build"))
            .frame(widgets::raised_frame(p))
            .backdrop_color(p.scrim)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(
                    Type::DisplayS
                        .rich(fill(t.remove_title, &[("name", &dialog.name)]))
                        .color(p.ink),
                );
                ui.add_space(space::S3);
                ui.label(Type::BodyS.rich(t.remove_body).color(p.ink_2));
                ui.add_space(space::S4);
                widgets::checkbox(ui, &mut dialog.delete_files, t.remove_delete_files);
                ui.add_space(space::S6);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm = if dialog.delete_files {
                        Button::danger(t.action_delete_build).icon(Icon::Trash)
                    } else {
                        Button::new(t.action_remove_from_list)
                    };
                    if ui.add(confirm).clicked() {
                        decision = Some(true);
                    }
                    if ui.add(Button::ghost(t.action_cancel)).clicked() {
                        decision = Some(false);
                    }
                });
            });
        if decision.is_none() && modal.should_close() {
            decision = Some(false);
        }
        match decision {
            Some(true) => {
                let action = Action::Remove {
                    id: dialog.id.clone(),
                    delete_files: dialog.delete_files,
                };
                self.actions.push(action);
                self.library_view.remove = None;
            }
            Some(false) => self.library_view.remove = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use kybos_core::{Arch, Os, RunningInstance, Target, Version};

    use super::*;
    use crate::app::testing::{body_width, draw, page_width};
    use crate::i18n;

    fn build(id: &str, version: Version, path: &str) -> InstalledBuild {
        InstalledBuild {
            id: BuildId(id.to_owned()),
            version,
            target: Target {
                os: Os::Windows,
                arch: Arch::X64,
            },
            path: PathBuf::from(path),
            label: None,
            favorite: false,
            launch: None,
            source: BuildSource::Downloaded {
                url: String::new(),
                sha256: None,
            },
            installed_at: 0,
        }
    }

    #[test]
    fn rows_fit_the_list_without_overlaps() {
        // A build added from a deep folder, with a custom name and every badge: its path is wider than the list.
        let mut long = build(
            "long",
            Version::new(4, 2, 12),
            "D:/Blender Builds/Studio Render Farm/Experimental Branches/Geometry Nodes Simulation/blender-4.2.12-stable+v42.a5f3c7d9e1b2-windows.amd64-release",
        );
        long.label = Some("Studio".to_owned());
        long.source = BuildSource::Imported;
        // A build in the default library folder: its path fits, but leaves less room than the actions need.
        let medium = build(
            "medium",
            Version::new(4, 5, 3),
            "C:/Users/someone/AppData/Roaming/Kybos/data/builds/blender-4.5.3-windows-x64",
        );
        let short = build("short", Version::new(3, 6, 23), "D:/Blender/3.6");
        let renamed = build("renamed", Version::new(4, 4, 3), "D:/Blender/4.4");
        let rows = [
            long.clone(),
            medium.clone(),
            short.clone(),
            renamed.clone(),
            long.clone(),
        ];
        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            for window in [1180.0, 900.0] {
                let ctx = egui::Context::default();
                kybos_ui::install(&ctx);
                let mut app = KybosApp::for_tests(&ctx);
                app.t = t;
                app.library.builds =
                    vec![long.clone(), medium.clone(), short.clone(), renamed.clone()];
                app.settings.preferred_build = Some(long.id.clone());
                app.running = (1..=2)
                    .map(|pid| RunningInstance {
                        pid,
                        build: long.id.clone(),
                        started_at: 0,
                        memory: 0,
                    })
                    .collect();
                app.library_view.rename =
                    Some((renamed.id.clone(), "Blender 4.4 for the studio".to_owned()));
                let width = body_width(page_width(window), space::S4);
                let drawn = draw(&ctx, width, |ui| app.build_rows(ui, &rows));
                if drawn.used.width() > width {
                    problems.push(format!(
                        "{language}, {window} wide window: rows take {} of a {width} wide list",
                        drawn.used.width()
                    ));
                }
                for (a, b) in drawn.overlaps {
                    problems.push(format!(
                        "{language}, {window} wide window: {a:?} overlaps {b:?}"
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    /// A temporary folder that is removed with everything in it when dropped.
    struct TempFolder(PathBuf);

    impl TempFolder {
        /// A new empty folder under the system temporary folder, unique within the test run.
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("kybos-library-test-{}-{index}", std::process::id()));
            std::fs::create_dir_all(&path).expect("the temporary folder is writable");
            Self(path)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            // A folder left behind only takes space in the temporary folder.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Gives `app` a library of two LTS builds that are present on disk; the second one is the default build with a running instance when `decorated` is set.
    ///
    /// The builds live in the returned folder, which has to outlive the drawing.
    fn two_lts_builds(app: &mut KybosApp, decorated: bool) -> TempFolder {
        let folder = TempFolder::new();
        let present = |id: &str, version: Version| {
            let path = folder.0.join(format!("blender-{version}-windows-x64"));
            std::fs::create_dir_all(&path).expect("the temporary folder is writable");
            std::fs::write(path.join("blender.exe"), b"")
                .expect("the temporary folder is writable");
            build(id, version, &path.to_string_lossy())
        };
        let current = present("current", Version::new(5, 3, 1));
        let previous = present("previous", Version::new(4, 5, 17));
        assert!(current.is_present() && previous.is_present());
        if decorated {
            app.settings.preferred_build = Some(previous.id.clone());
            app.running = vec![RunningInstance {
                pid: 1,
                build: previous.id.clone(),
                started_at: 0,
                memory: 0,
            }];
        }
        app.library.builds = vec![current, previous];
        folder
    }

    #[test]
    fn row_actions_give_up_the_launch_label_before_the_icons() {
        let launch = 100.0;
        let text = 200.0;
        let labelled = RowActions::Labelled.width(launch) + text;
        let icons = RowActions::Icons.width(launch) + text;
        let menu = RowActions::Menu.width(launch) + text;
        assert!(menu < icons && icons < labelled);
        assert_eq!(
            RowActions::fit(labelled, launch, text),
            RowActions::Labelled
        );
        assert_eq!(
            RowActions::fit(labelled - 1.0, launch, text),
            RowActions::Icons
        );
        assert_eq!(RowActions::fit(icons, launch, text), RowActions::Icons);
        assert_eq!(RowActions::fit(icons - 1.0, launch, text), RowActions::Menu);
        // A row too narrow even for the menu arrangement keeps it and lets the badges wrap.
        assert_eq!(RowActions::fit(menu - 50.0, launch, text), RowActions::Menu);
    }

    #[test]
    fn header_actions_stay_beside_the_title() {
        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            for window in [1180.0, 900.0] {
                let ctx = egui::Context::default();
                kybos_ui::install(&ctx);
                let mut app = KybosApp::for_tests(&ctx);
                app.t = t;
                let _builds = two_lts_builds(&mut app, false);
                let width = page_width(window);
                let drawn = draw(&ctx, width, |ui| app.library_page(ui));
                if drawn.used.width() > width {
                    problems.push(format!(
                        "{language}, {window} wide window: the page takes {} of {width}",
                        drawn.used.width()
                    ));
                }
                for (a, b) in drawn.overlaps {
                    problems.push(format!(
                        "{language}, {window} wide window: {a:?} overlaps {b:?}"
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn badges_of_the_default_running_build_stay_on_one_line() {
        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            for window in [1180.0, 900.0] {
                let mut heights = Vec::new();
                for decorated in [false, true] {
                    let ctx = egui::Context::default();
                    kybos_ui::install(&ctx);
                    let mut app = KybosApp::for_tests(&ctx);
                    app.t = t;
                    let _builds = two_lts_builds(&mut app, decorated);
                    let drawn = draw(&ctx, page_width(window), |ui| app.library_page(ui));
                    heights.push(drawn.used.height());
                }
                if heights[1] > heights[0] {
                    problems.push(format!(
                        "{language}, {window} wide window: the badges make the page {} taller",
                        heights[1] - heights[0]
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
