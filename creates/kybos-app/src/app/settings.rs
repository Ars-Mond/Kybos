//! Settings page: library folder, interface, background behaviour, updates, `.blend` association, default launch options, and the About section with the third-party notices.

use egui::{CornerRadius, Frame, Margin, ScrollArea, Ui};
use kybos_core::settings::UpdateSettings;
use kybos_core::time::format_utc;
use kybos_core::{InstalledBuild, Language, Series, Settings, ThemePreference};
use kybos_platform::association::AssociationStatus;
use kybos_ui::tokens::{radius, space};
use kybos_ui::widgets::{self, Button, ControlSize, Strip};
use kybos_ui::{Icon, Palette, Tone, Type};

use super::{Action, KybosApp, editor};
use crate::format::fill;
use crate::notices;

/// Height of the well that shows the third-party notices.
const NOTICES_HEIGHT: f32 = 360.0;

/// State of the settings page between frames.
pub(super) struct SettingsView {
    /// Text of the extra LTS field as typed.
    extra_lts: String,
    /// Whether [`SettingsView::extra_lts`] failed to parse.
    extra_lts_invalid: bool,
    /// Whether the About section shows the third-party notices.
    notices_open: bool,
    /// The notices wrapped into lines, with the width in characters they were wrapped for.
    notices_lines: Option<(usize, Vec<String>)>,
}

impl SettingsView {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            extra_lts: format_series(&settings.extra_lts),
            extra_lts_invalid: false,
            notices_open: false,
            notices_lines: None,
        }
    }
}

/// Formats series as `3.6, 4.1`.
fn format_series(series: &[Series]) -> String {
    series
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parses a list of series separated by commas or spaces.
fn parse_series(text: &str) -> Option<Vec<Series>> {
    let mut list = Vec::new();
    for part in text.split([',', ' ', ';']).filter(|p| !p.is_empty()) {
        let series: Series = part.parse().ok()?;
        if !list.contains(&series) {
            list.push(series);
        }
    }
    Some(list)
}

fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let head = Strip {
        left: title,
        right: None,
        tone: Tone::Inverse,
    };
    let inner = widgets::body(ui, Some(head), space::S5, add).inner;
    ui.add_space(space::S6);
    inner
}

impl KybosApp {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        widgets::page_header(ui, t.settings_title, t.settings_description);
        ui.add_space(space::S8);
        self.library_settings(ui);
        self.interface_settings(ui);
        self.background_settings(ui);
        self.update_settings(ui);
        self.association_settings(ui);
        self.launch_settings(ui);
        self.about_settings(ui);
    }

    fn library_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let dir = self.library_dir();
        section(ui, t.settings_library, |ui| {
            let p = Palette::of(ui);
            widgets::field(
                ui,
                t.settings_library_folder,
                Some(t.settings_library_folder_help),
                None,
                |ui| {
                    ui.label(Type::Data.rich(dir.display().to_string()).color(p.ink));
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(t.action_change)
                                    .icon(Icon::Folder)
                                    .size(ControlSize::Small),
                            )
                            .clicked()
                        {
                            self.actions.push(Action::ChangeLibraryDir);
                        }
                        if ui
                            .add(
                                Button::ghost(t.action_open_folder)
                                    .size(ControlSize::Small)
                                    .enabled(dir.is_dir()),
                            )
                            .clicked()
                        {
                            self.actions.push(Action::OpenPath(dir.clone()));
                        }
                        if self.settings.library_dir.is_some()
                            && ui
                                .add(Button::ghost(t.action_reset).size(ControlSize::Small))
                                .clicked()
                        {
                            self.settings.library_dir = None;
                        }
                    });
                },
            );
            ui.add_space(space::S3);
            widgets::switch_row(
                ui,
                &mut self.settings.show_legacy_releases,
                t.settings_legacy,
                Some(t.settings_legacy_help),
            );
        });
    }

    fn interface_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        section(ui, t.settings_interface, |ui| {
            widgets::field(ui, t.settings_language, None, None, |ui| {
                widgets::segmented(
                    ui,
                    &mut self.settings.language,
                    &[
                        (Language::System, t.option_system),
                        (Language::English, "English"),
                        (Language::Russian, "Русский"),
                    ],
                );
            });
            ui.add_space(space::S3);
            widgets::field(ui, t.settings_theme, None, None, |ui| {
                widgets::segmented(
                    ui,
                    &mut self.settings.theme,
                    &[
                        (ThemePreference::System, t.option_system),
                        (ThemePreference::Light, t.theme_light),
                        (ThemePreference::Dark, t.theme_dark),
                    ],
                );
            });
        });
    }

    fn background_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let tray = self.tray.is_some();
        section(ui, t.settings_background, |ui| {
            widgets::switch_row(
                ui,
                &mut self.settings.autostart,
                t.settings_autostart,
                Some(t.settings_autostart_help),
            );
            ui.add_space(space::S3);
            ui.add_enabled_ui(tray, |ui| {
                widgets::switch_row(
                    ui,
                    &mut self.settings.close_to_tray,
                    t.settings_close_to_tray,
                    Some(t.settings_close_to_tray_help),
                );
            });
            if !tray {
                ui.add_space(space::S2);
                widgets::banner(ui, Tone::Warning, t.settings_no_tray, None);
            }
        });
    }

    fn update_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let last_check = self.state.last_check;
        let last_error = self.state.last_error.clone();
        let checking = self.checking_updates;
        section(ui, t.settings_updates, |ui| {
            let p = Palette::of(ui);
            let updates = &mut self.settings.updates;
            widgets::switch_row(
                ui,
                &mut updates.enabled,
                t.settings_updates_enabled,
                Some(t.settings_updates_enabled_help),
            );
            ui.add_space(space::S3);
            ui.add_enabled_ui(updates.enabled, |ui| {
                widgets::field(
                    ui,
                    t.settings_interval,
                    Some(t.settings_interval_help),
                    None,
                    |ui| {
                        ui.add(
                            egui::DragValue::new(&mut updates.interval_hours)
                                .range(
                                    UpdateSettings::MIN_INTERVAL_HOURS
                                        ..=UpdateSettings::MAX_INTERVAL_HOURS,
                                )
                                .speed(0.2)
                                .suffix(t.unit_hours),
                        );
                    },
                );
            });
            ui.add_space(space::S3);
            widgets::switch_row(
                ui,
                &mut updates.auto_install_lts,
                t.settings_auto_lts,
                Some(t.settings_auto_lts_help),
            );
            ui.add_space(space::S3);
            ui.add_enabled_ui(updates.auto_install_lts, |ui| {
                widgets::switch_row(
                    ui,
                    &mut updates.remove_replaced_lts,
                    t.settings_remove_replaced,
                    Some(t.settings_remove_replaced_help),
                );
            });
            ui.add_space(space::S3);
            let error = self
                .settings_view
                .extra_lts_invalid
                .then_some(t.settings_extra_lts_error);
            widgets::field(
                ui,
                t.settings_extra_lts,
                Some(t.settings_extra_lts_help),
                error,
                |ui| {
                    if widgets::text_field(ui, &mut self.settings_view.extra_lts, "3.6, 4.1")
                        .changed()
                    {
                        match parse_series(&self.settings_view.extra_lts) {
                            Some(list) => {
                                self.settings.extra_lts = list;
                                self.settings_view.extra_lts_invalid = false;
                            }
                            None => self.settings_view.extra_lts_invalid = true,
                        }
                    }
                },
            );
            ui.add_space(space::S4);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        Button::new(t.action_check_now)
                            .icon(Icon::Refresh)
                            .size(ControlSize::Small)
                            .enabled(!checking),
                    )
                    .clicked()
                {
                    self.actions.push(Action::CheckUpdates);
                }
                let text = match last_check {
                    Some(time) => fill(t.updates_last_check, &[("time", &format_utc(time))]),
                    None => t.updates_never_checked.to_owned(),
                };
                ui.label(Type::Caption.rich(text).color(p.ink_3));
            });
            if let Some(err) = last_error {
                ui.add_space(space::S2);
                ui.label(
                    Type::Caption
                        .rich(fill(t.updates_error, &[("error", &err)]))
                        .color(p.danger_ink),
                );
            }
        });
    }

    fn association_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let builds: Vec<InstalledBuild> = self
            .library
            .sorted()
            .into_iter()
            .filter(|b| b.is_present())
            .cloned()
            .collect();
        let (tone, status) = match &self.association {
            AssociationStatus::Registered => (Tone::Success, t.association_registered.to_owned()),
            AssociationStatus::NotRegistered => {
                (Tone::Neutral, t.association_not_registered.to_owned())
            }
            AssociationStatus::Overridden(program) => (
                Tone::Warning,
                fill(t.association_overridden, &[("program", program)]),
            ),
            AssociationStatus::Unknown => (Tone::Info, t.association_unknown.to_owned()),
        };
        let registered = matches!(
            self.association,
            AssociationStatus::Registered | AssociationStatus::Overridden(_)
        );
        section(ui, t.settings_association, |ui| {
            let p = Palette::of(ui);
            widgets::status(ui, tone, &status);
            ui.add_space(space::S3);
            widgets::field(
                ui,
                t.settings_preferred,
                Some(t.settings_preferred_help),
                None,
                |ui| {
                    let current = self
                        .settings
                        .preferred_build
                        .as_ref()
                        .and_then(|id| builds.iter().find(|b| &b.id == id))
                        .map_or_else(
                            || t.preferred_newest.to_owned(),
                            InstalledBuild::display_name,
                        );
                    egui::ComboBox::from_id_salt("kybos-preferred")
                        .width(320.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.settings.preferred_build,
                                None,
                                t.preferred_newest,
                            );
                            for build in &builds {
                                let label =
                                    format!("{}  ·  {}", build.display_name(), build.target);
                                ui.selectable_value(
                                    &mut self.settings.preferred_build,
                                    Some(build.id.clone()),
                                    label,
                                );
                            }
                        });
                },
            );
            if cfg!(target_os = "macos") {
                ui.add_space(space::S2);
                ui.label(Type::Caption.rich(t.association_macos_note).color(p.ink_3));
            }
            ui.add_space(space::S4);
            ui.horizontal(|ui| {
                let label = if registered {
                    t.action_reregister
                } else {
                    t.action_register
                };
                if ui
                    .add(
                        Button::new(label)
                            .icon(Icon::Link)
                            .size(ControlSize::Small)
                            .enabled(!builds.is_empty()),
                    )
                    .clicked()
                {
                    self.actions.push(Action::RegisterAssociation);
                }
                if registered
                    && ui
                        .add(Button::ghost(t.action_unregister).size(ControlSize::Small))
                        .clicked()
                {
                    self.actions.push(Action::UnregisterAssociation);
                }
            });
        });
    }

    fn launch_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let preview = editor::command_preview(&self.settings.default_launch);
        section(ui, t.settings_launch, |ui| {
            let p = Palette::of(ui);
            ui.label(Type::BodyS.rich(t.settings_launch_help).color(p.ink_2));
            ui.add_space(space::S2);
            editor::preview_frame(ui, &preview);
            ui.add_space(space::S3);
            if ui
                .add(
                    Button::new(t.action_edit_defaults)
                        .icon(Icon::Settings)
                        .size(ControlSize::Small),
                )
                .clicked()
            {
                self.actions.push(Action::EditLaunch(None));
            }
        });
    }

    fn about_settings(&mut self, ui: &mut Ui) {
        let t = self.t;
        let data = self.dirs.data.clone();
        let log = self.dirs.log_file();
        let app_update = self.state.app_update.clone();
        let last_app_check = self.state.last_app_check;
        let last_app_error = self.state.last_app_error.clone();
        let checking_app = self.checking_app_release;
        section(ui, t.settings_about, |ui| {
            let p = Palette::of(ui);
            ui.horizontal(|ui| {
                ui.label(Type::Label.rich(t.about_version).color(p.ink_3));
                ui.label(Type::Data.rich(env!("CARGO_PKG_VERSION")).color(p.ink));
            });
            ui.add_space(space::S2);
            ui.horizontal(|ui| {
                let check = Button::new(t.action_check_app_release)
                    .icon(Icon::Refresh)
                    .size(ControlSize::Small)
                    .enabled(!checking_app);
                if ui.add(check).clicked() {
                    self.actions.push(Action::CheckAppRelease);
                }
                if app_update.is_some() {
                    let open = Button::primary(t.action_open_app_release)
                        .icon(Icon::Download)
                        .size(ControlSize::Small);
                    if ui.add(open).clicked() {
                        self.actions.push(Action::OpenAppRelease);
                    }
                }
            });
            ui.add_space(space::S1);
            let (status, color) = match (&app_update, last_app_check) {
                (Some(update), _) => (
                    fill(
                        t.about_app_update,
                        &[("version", &super::app_version_text(update.version))],
                    ),
                    p.info_ink,
                ),
                (None, Some(time)) => (
                    format!(
                        "{} {}",
                        t.about_app_latest,
                        fill(t.updates_last_check, &[("time", &format_utc(time))])
                    ),
                    p.ink_3,
                ),
                (None, None) => (t.updates_never_checked.to_owned(), p.ink_3),
            };
            ui.label(Type::Caption.rich(status).color(color));
            if let Some(err) = &last_app_error {
                ui.label(
                    Type::Caption
                        .rich(fill(t.toast_app_check_failed, &[("error", err)]))
                        .color(p.danger_ink),
                );
            }
            ui.add_space(space::S3);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        Button::ghost(t.action_open_data)
                            .icon(Icon::Folder)
                            .size(ControlSize::Small),
                    )
                    .clicked()
                {
                    self.actions.push(Action::OpenPath(data.clone()));
                }
                if ui
                    .add(
                        Button::ghost(t.action_open_log)
                            .icon(Icon::File)
                            .size(ControlSize::Small)
                            .enabled(log.is_file()),
                    )
                    .clicked()
                {
                    self.actions.push(Action::OpenPath(log.clone()));
                }
            });
            ui.add_space(space::S5);
            ui.label(Type::ControlS.rich(t.about_notices).color(p.ink));
            if notices::TEXT.is_empty() {
                ui.label(Type::Caption.rich(t.about_notices_missing).color(p.ink_2));
                return;
            }
            ui.label(Type::Caption.rich(t.about_notices_help).color(p.ink_2));
            ui.add_space(space::S2);
            let view = &mut self.settings_view;
            let label = if view.notices_open {
                t.action_hide_notices
            } else {
                t.action_show_notices
            };
            if ui
                .add(
                    Button::ghost(label)
                        .icon(Icon::File)
                        .size(ControlSize::Small),
                )
                .clicked()
            {
                view.notices_open = !view.notices_open;
            }
            if view.notices_open {
                ui.add_space(space::S2);
                notices_well(ui, &mut view.notices_lines);
            }
        });
    }
}

/// Shows the third-party notices in a scrolling well.
///
/// The lines are wrapped to the width of the well once per width, and only the visible ones are laid out, so the long text costs little per frame.
fn notices_well(ui: &mut Ui, lines: &mut Option<(usize, Vec<String>)>) {
    let p = Palette::of(ui);
    let font = Type::Data.font();
    let (row_height, char_width) = ui
        .ctx()
        .fonts_mut(|fonts| (fonts.row_height(&font), fonts.glyph_width(&font, 'M')));
    Frame::new()
        .fill(p.well)
        .corner_radius(CornerRadius::same(radius::PART))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The scroll bar floats over the text, so the lines stop short of it.
            let scroll = &ui.spacing().scroll;
            let bar = scroll.bar_inner_margin + scroll.bar_width + scroll.bar_outer_margin;
            // The mono face gives every character the width of `M`; truncation is intended, as a partial character does not fit.
            let width = ((ui.available_width() - bar) / char_width.max(1.0)).max(20.0) as usize;
            if lines.as_ref().is_none_or(|(wrapped, _)| *wrapped != width) {
                *lines = Some((width, notices::wrap(notices::TEXT, width)));
            }
            let lines = lines
                .as_ref()
                .map_or(&[][..], |(_, lines)| lines.as_slice());
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("third-party-notices")
                .max_height(NOTICES_HEIGHT)
                .auto_shrink([false, true])
                .show_rows(ui, row_height, lines.len(), |ui, rows| {
                    for line in lines.get(rows).unwrap_or_default() {
                        ui.add(
                            egui::Label::new(Type::Data.rich(line.as_str()).color(p.ink)).extend(),
                        );
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_lists_parse_and_format() {
        let list = parse_series("3.6, 4.1 4.1").unwrap();
        assert_eq!(
            list,
            vec![Series { major: 3, minor: 6 }, Series { major: 4, minor: 1 }]
        );
        assert_eq!(format_series(&list), "3.6, 4.1");
        assert_eq!(parse_series(""), Some(Vec::new()));
        assert_eq!(parse_series("4.x"), None);
    }

    #[test]
    fn settings_fit_the_page_without_overlaps() {
        use crate::app::testing::{draw, page_width};
        use crate::i18n;

        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            for window in [1180.0, 900.0] {
                let ctx = egui::Context::default();
                kybos_ui::install(&ctx);
                let mut app = KybosApp::for_tests(&ctx);
                app.t = t;
                let width = page_width(window);
                let drawn = draw(&ctx, width, |ui| app.settings_page(ui));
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
