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

/// Width of the icon actions at the end of a build row: seven icon buttons, the gaps after them and the space before the launch button.
const ROW_ICON_ACTIONS_WIDTH: f32 = 7.0 * (size::CONTROL_M + space::S1) + space::S2;

/// Narrowest text column of a build row beside a labelled launch button: room for the widest badge and a few words of the name. A narrower row shows the launch button as an icon.
const ROW_MIN_TEXT_WIDTH: f32 = 160.0;

impl KybosApp {
    pub(super) fn library_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let has_builds = !self.library.builds.is_empty();
        ui.horizontal(|ui| {
            ui.vertical(|ui| widgets::page_header(ui, t.library_title, t.library_description));
            if has_builds {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Button::primary(t.action_install_build).icon(Icon::Download))
                        .clicked()
                    {
                        self.actions.push(Action::Navigate(Page::Catalog));
                    }
                    if ui
                        .add(Button::new(t.action_add_folder).icon(Icon::Folder))
                        .clicked()
                    {
                        self.actions.push(Action::AddFolder);
                    }
                    let scan = IconButton::new(Icon::Search, t.action_scan_library)
                        .variant(Variant::Ghost);
                    if ui.add(scan).clicked() {
                        self.actions.push(Action::ScanLibrary);
                    }
                });
            }
        });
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
        widgets::body(ui, Some(head), space::S4, |ui| {
            for (index, build) in builds.iter().enumerate() {
                if index > 0 {
                    ui.add_space(space::S2);
                    separator(ui);
                    ui.add_space(space::S2);
                }
                self.build_row(ui, build);
            }
        });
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

    fn build_row(&mut self, ui: &mut Ui, build: &InstalledBuild) {
        let t = self.t;
        let p = Palette::of(ui);
        let present = build.is_present();
        let preferred = self.settings.preferred_build.as_ref() == Some(&build.id);
        let running = self.running_count(&build.id);
        let latest_patch = self
            .library
            .builds
            .iter()
            .filter(|b| b.series() == build.series())
            .map(|b| b.version.patch)
            .max();
        let lts = is_lts(build.series(), latest_patch, &self.settings.extra_lts);
        let busy = self
            .jobs
            .iter()
            .any(|j| matches!(&j.kind, JobKind::Move(id) | JobKind::Delete(id) if id == &build.id));
        let can_launch = present && !busy;
        let launch = Button::new(t.action_launch)
            .icon(Icon::Play)
            .enabled(can_launch);
        ui.horizontal(|ui| {
            // Truncated labels take all the width they are given, so the text column gets only what the actions leave; otherwise the actions land past the row's edge or over the text.
            let room = ui.available_width() - ROW_ICON_ACTIONS_WIDTH - space::S4;
            let labelled_width = launch.width(ui);
            let compact = room - labelled_width < ROW_MIN_TEXT_WIDTH;
            let launch_width = if compact {
                size::CONTROL_M
            } else {
                labelled_width
            };
            let text_width = (room - launch_width).max(0.0);
            ui.vertical(|ui| {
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
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = space::S1 + 2.0;
                    if build.label.is_some() {
                        ui.label(Type::Data.rich(build.version.to_string()).color(p.ink_2));
                    }
                    ui.label(Type::Label.rich(build.target.to_string()).color(p.ink_3));
                    if lts {
                        widgets::badge(ui, "LTS", Tone::Info);
                    }
                    if preferred {
                        widgets::badge(ui, t.badge_preferred, Tone::Inverse);
                    }
                    if running > 0 {
                        widgets::badge(
                            ui,
                            &fill(t.badge_running, &[("count", &running.to_string())]),
                            Tone::Success,
                        );
                    }
                    if !present {
                        widgets::badge(ui, t.badge_missing, Tone::Danger);
                    }
                    if matches!(build.source, BuildSource::Imported) {
                        widgets::badge(ui, t.badge_external, Tone::Neutral);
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
                let remove = IconButton::new(Icon::Trash, t.action_remove)
                    .variant(Variant::Ghost)
                    .enabled(!busy);
                if ui.add(remove).clicked() {
                    self.library_view.remove = Some(RemoveDialog {
                        id: build.id.clone(),
                        name: build.display_name(),
                        delete_files: present
                            && matches!(build.source, BuildSource::Downloaded { .. }),
                    });
                }
                let move_button = IconButton::new(Icon::ArrowUpRight, t.action_move)
                    .variant(Variant::Ghost)
                    .enabled(present && !busy);
                if ui.add(move_button).clicked() {
                    self.actions.push(Action::MoveBuild(build.id.clone()));
                }
                let rename = IconButton::new(Icon::Edit, t.action_rename).variant(Variant::Ghost);
                if ui.add(rename).clicked() {
                    self.library_view.rename =
                        Some((build.id.clone(), build.label.clone().unwrap_or_default()));
                }
                let folder = IconButton::new(Icon::Folder, t.action_open_folder)
                    .variant(Variant::Ghost)
                    .enabled(build.path.is_dir());
                if ui.add(folder).clicked() {
                    self.actions.push(Action::OpenPath(build.path.clone()));
                }
                let options = IconButton::new(Icon::Settings, t.action_launch_options)
                    .variant(Variant::Ghost)
                    .selected(build.launch.is_some());
                if ui.add(options).clicked() {
                    self.actions
                        .push(Action::EditLaunch(Some(build.id.clone())));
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
                let launched = if compact {
                    let icon = IconButton::new(Icon::Play, t.action_launch)
                        .variant(Variant::Secondary)
                        .enabled(can_launch);
                    ui.add(icon)
                } else {
                    ui.add(launch)
                };
                if launched.clicked() {
                    self.actions.push(Action::Launch(build.id.clone()));
                }
            });
        });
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
        let rows = [&long, &medium, &short, &renamed, &long];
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
                let drawn = draw(&ctx, width, |ui| {
                    for build in rows {
                        app.build_row(ui, build);
                    }
                });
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
}
