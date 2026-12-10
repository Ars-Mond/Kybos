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
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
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
                ui.horizontal(|ui| {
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
                let launch = Button::new(t.action_launch)
                    .icon(Icon::Play)
                    .enabled(present && !busy);
                if ui.add(launch).clicked() {
                    self.actions.push(Action::Launch(build.id.clone()));
                }
            });
        });
    }

    fn rename_field(&mut self, ui: &mut Ui, id: &BuildId) {
        let t = self.t;
        let mut finish = None;
        if let Some((_, label)) = &mut self.library_view.rename {
            ui.horizontal(|ui| {
                let response = ui.add_sized(
                    vec2(260.0, 28.0),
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
