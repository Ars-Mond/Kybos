//! Add-ons page: the add-ons and extensions installed for a build and which of them are enabled, with filters, copying and export of the list to a text file.

use std::path::{Path, PathBuf};

use egui::{Align, Layout, Ui};
use kybos_addons::{Addon, Kind, Origin, PrefsState, Report, ScanRequest, State};
use kybos_core::time::{format_date, now_unix};
use kybos_core::{BuildId, InstalledBuild, Os};
use kybos_ui::tokens::{size, space};
use kybos_ui::widgets::{self, Button, IconButton, Strip, Variant};
use kybos_ui::{Icon, Palette, Tone, Type};

use super::profiles::build_combo;
use super::{Action, KybosApp, separator};
use crate::format::fill;
use crate::i18n::Strings;

/// Which add-ons the list shows by state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum StateFilter {
    #[default]
    All,
    Enabled,
    Disabled,
    Missing,
}

/// Which add-ons the list shows by packaging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum KindFilter {
    #[default]
    All,
    Legacy,
    Extension,
}

/// Order of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SortKey {
    #[default]
    Name,
    Author,
    State,
}

/// What one copied or exported line holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineFormat {
    /// The name alone.
    Name,
    /// The name followed by the version.
    NameVersion,
    /// The absolute path of the add-on's folder or file.
    Path,
}

/// Filters and order of the list.
#[derive(Debug, Clone, Default)]
struct Filter {
    search: String,
    state: StateFilter,
    kind: KindFilter,
    sort: SortKey,
    /// Shows bundled add-ons that are turned off, which are hidden by default because every build ships many of them.
    show_builtin: bool,
}

/// State of the add-ons page between frames.
#[derive(Default)]
pub(super) struct AddonsView {
    /// The build whose add-ons are shown.
    build: Option<BuildId>,
    /// The last scan and the build it belongs to.
    report: Option<(BuildId, Report)>,
    /// Generation and build of the scan in flight.
    pending: Option<(u64, BuildId)>,
    generation: u64,
    /// Set when the shown build should be scanned again on the next frame.
    stale: bool,
    filter: Filter,
}

impl AddonsView {
    /// Asks for a fresh scan the next time the page is drawn.
    pub(super) fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Takes a finished scan unless a newer one was started since.
    pub(super) fn on_report(&mut self, generation: u64, report: Report) {
        if let Some((_, build)) = self.pending.take_if(|(g, _)| *g == generation) {
            self.report = Some((build, report));
        }
    }

    fn needs_scan(&self, build: &BuildId) -> bool {
        if self.stale {
            return true;
        }
        match (&self.pending, &self.report) {
            (Some((_, pending)), _) => pending != build,
            (None, Some((scanned, _))) => scanned != build,
            (None, None) => true,
        }
    }
}

/// Width of the actions at the end of an add-on row: two icon buttons and the gap between them.
const ROW_ACTIONS_WIDTH: f32 = 2.0 * size::CONTROL_M + space::S1;

/// What the user asked for while the page was drawn, applied after the widgets.
#[derive(Default)]
struct Intent {
    refresh: bool,
    copy: Option<String>,
    open: Option<PathBuf>,
    export: Option<LineFormat>,
}

impl KybosApp {
    pub(super) fn addons_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        widgets::page_header(ui, t.addons_title, t.addons_description);
        ui.add_space(space::S8);
        let builds: Vec<InstalledBuild> = self
            .library
            .sorted()
            .into_iter()
            .filter(|b| b.is_present() && b.target.os == Os::host())
            .cloned()
            .collect();
        if builds.is_empty() {
            widgets::body(ui, None, space::S6, |ui| {
                widgets::empty_state(
                    ui,
                    Icon::Grid,
                    t.addons_no_builds_title,
                    t.addons_no_builds,
                    |_| {},
                );
            });
            return;
        }
        let view = &mut self.addons_view;
        if view
            .build
            .as_ref()
            .is_none_or(|id| !builds.iter().any(|b| &b.id == id))
        {
            view.build = self
                .settings
                .preferred_build
                .clone()
                .filter(|id| builds.iter().any(|b| &b.id == id))
                .or_else(|| builds.first().map(|b| b.id.clone()));
        }
        self.schedule_addons_scan();

        let mut intent = Intent::default();
        let AddonsView {
            build: selected,
            report,
            pending,
            filter,
            ..
        } = &mut self.addons_view;
        let scanning = pending.is_some();
        widgets::body(ui, None, space::S5, |ui| {
            ui.horizontal(|ui| {
                widgets::field(ui, t.addons_build, None, None, |ui| {
                    build_combo(ui, "kybos-addons-build", &builds, selected);
                });
                ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                    let export = ui.add(Button::new(t.addons_export).icon(Icon::Upload));
                    egui::Popup::menu(&export).show(|ui| {
                        for (format, label) in [
                            (LineFormat::Name, t.addons_export_names),
                            (LineFormat::NameVersion, t.addons_export_names_versions),
                            (LineFormat::Path, t.addons_export_paths),
                        ] {
                            if ui.button(label).clicked() {
                                intent.export = Some(format);
                            }
                        }
                    });
                    let refresh = IconButton::new(Icon::Refresh, t.action_refresh)
                        .variant(Variant::Ghost)
                        .enabled(!scanning);
                    if ui.add(refresh).clicked() {
                        intent.refresh = true;
                    }
                });
            });
        });
        let Some(build) = selected
            .as_ref()
            .and_then(|id| builds.iter().find(|b| &b.id == id))
            .cloned()
        else {
            return;
        };
        let current = report
            .as_ref()
            .filter(|(id, _)| id == &build.id)
            .map(|(_, report)| report);
        ui.add_space(space::S6);
        let Some(current) = current else {
            widgets::body(ui, None, space::S5, |ui| {
                let p = Palette::of(ui);
                ui.label(Type::Label.rich(t.addons_scanning).color(p.ink_3));
                ui.add_space(space::S2);
                widgets::progress_bar(ui, None);
            });
            self.apply_addons_intent(intent, &build, &[]);
            return;
        };
        prefs_notice(ui, t, current);
        ui.add_space(space::S6);
        stats(ui, t, &current.addons);
        ui.add_space(space::S6);
        filter_bar(ui, t, filter);
        ui.add_space(space::S6);
        let shown = visible(&current.addons, filter);
        let right = fill(t.addons_shown, &[("count", &shown.len().to_string())]);
        let head = Strip {
            left: t.addons_list,
            right: Some(&right),
            tone: Tone::Inverse,
        };
        widgets::body(ui, Some(head), space::S4, |ui| {
            if shown.is_empty() {
                let p = Palette::of(ui);
                let text = if current.addons.is_empty() {
                    t.addons_empty
                } else {
                    t.addons_no_matches
                };
                ui.label(Type::Caption.rich(text).color(p.ink_3));
                return;
            }
            for (index, addon) in shown.iter().enumerate() {
                if index > 0 {
                    ui.add_space(space::S2);
                    separator(ui);
                    ui.add_space(space::S2);
                }
                addon_row(ui, t, addon, &mut intent);
            }
        });
        let lines: Vec<String> = intent
            .export
            .map(|format| shown.iter().filter_map(|a| line(a, format)).collect())
            .unwrap_or_default();
        self.apply_addons_intent(intent, &build, &lines);
    }

    /// Starts a scan of the selected build when the page has none for it yet.
    fn schedule_addons_scan(&mut self) {
        let Some(build) = self
            .addons_view
            .build
            .as_ref()
            .and_then(|id| self.library.get(id))
            .filter(|b| b.is_present())
            .cloned()
        else {
            return;
        };
        if self.addons_view.needs_scan(&build.id) {
            self.start_addons_scan(&build);
        }
    }

    fn start_addons_scan(&mut self, build: &InstalledBuild) {
        let view = &mut self.addons_view;
        view.generation += 1;
        view.pending = Some((view.generation, build.id.clone()));
        view.stale = false;
        self.services
            .scan_addons(view.generation, ScanRequest::for_build(build));
    }

    fn apply_addons_intent(&mut self, intent: Intent, build: &InstalledBuild, lines: &[String]) {
        if intent.refresh {
            self.start_addons_scan(build);
        }
        if let Some(text) = intent.copy {
            self.ctx.copy_text(text);
            self.toast(Tone::Success, self.t.toast_copied);
        }
        if let Some(path) = intent.open {
            self.actions.push(Action::OpenPath(path));
        }
        if intent.export.is_some() {
            self.save_addon_list(build, lines);
        }
    }

    fn save_addon_list(&mut self, build: &InstalledBuild, lines: &[String]) {
        let t = self.t;
        if lines.is_empty() {
            self.toast(Tone::Info, t.toast_addons_nothing_to_export);
            return;
        }
        let file_name = format!(
            "kybos-addons-{}-{}.txt",
            build.version,
            format_date(now_unix())
        );
        let Some(dest) = rfd::FileDialog::new()
            .set_title(t.dialog_export_addons)
            .add_filter(t.filter_text, &["txt"])
            .set_file_name(file_name)
            .save_file()
        else {
            return;
        };
        let count = lines.len().to_string();
        match std::fs::write(&dest, export_text(lines)) {
            Ok(()) => {
                log::info!("saved {count} add-on lines to {}", dest.display());
                let text = fill(
                    t.toast_addons_exported,
                    &[("count", &count), ("path", &dest.display().to_string())],
                );
                self.toast(Tone::Success, text);
            }
            Err(err) => {
                log::warn!("cannot save the add-on list to {}: {err}", dest.display());
                let text = fill(t.toast_addons_export_failed, &[("error", &err.to_string())]);
                self.toast(Tone::Danger, text);
            }
        }
    }
}

/// Where the enabled states come from, or why they are unknown.
fn prefs_notice(ui: &mut Ui, t: &Strings, report: &Report) {
    let p = Palette::of(ui);
    match &report.prefs {
        PrefsState::Loaded => {
            if let Some(path) = &report.prefs_path {
                let text = fill(
                    t.addons_prefs_file,
                    &[("path", &path.display().to_string())],
                );
                ui.add(egui::Label::new(Type::Caption.rich(text).color(p.ink_3)).truncate());
            }
        }
        PrefsState::Missing => {
            widgets::banner(ui, Tone::Info, t.addons_prefs_missing, None);
        }
        PrefsState::Unreadable(error) => {
            let text = fill(t.addons_prefs_unreadable, &[("error", error)]);
            widgets::banner(ui, Tone::Warning, &text, None);
        }
    }
}

fn stats(ui: &mut Ui, t: &Strings, addons: &[Addon]) {
    let totals = Totals::of(addons);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S10;
        widgets::stat(ui, t.addons_stat_installed, &totals.installed.to_string());
        widgets::stat(ui, t.addons_stat_enabled, &totals.enabled.to_string());
        widgets::stat(ui, t.addons_stat_builtin, &totals.builtin.to_string());
        widgets::stat(ui, t.addons_stat_missing, &totals.missing.to_string());
    });
}

fn filter_bar(ui: &mut Ui, t: &Strings, filter: &mut Filter) {
    let p = Palette::of(ui);
    widgets::text_field(ui, &mut filter.search, t.addons_search_hint);
    ui.add_space(space::S3);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(space::S4, space::S2);
        wrap_block(ui, "state", |ui| {
            widgets::segmented(
                ui,
                &mut filter.state,
                &[
                    (StateFilter::All, t.addons_state_all),
                    (StateFilter::Enabled, t.addons_state_enabled),
                    (StateFilter::Disabled, t.addons_state_disabled),
                    (StateFilter::Missing, t.addons_state_missing),
                ],
            );
        });
        wrap_block(ui, "kind", |ui| {
            widgets::segmented(
                ui,
                &mut filter.kind,
                &[
                    (KindFilter::All, t.addons_kind_all),
                    (KindFilter::Legacy, t.addons_kind_legacy),
                    (KindFilter::Extension, t.addons_kind_extension),
                ],
            );
        });
        wrap_block(ui, "sort", |ui| {
            ui.spacing_mut().item_spacing.x = space::S2;
            ui.label(Type::Label.rich(t.addons_sort).color(p.ink_3));
            widgets::segmented(
                ui,
                &mut filter.sort,
                &[
                    (SortKey::Name, t.addons_sort_name),
                    (SortKey::Author, t.addons_sort_author),
                    (SortKey::State, t.addons_sort_state),
                ],
            );
        });
    });
    ui.add_space(space::S3);
    widgets::checkbox(ui, &mut filter.show_builtin, t.addons_show_builtin);
}

/// Adds `add_contents` in one line as a single block of a wrapping row, so the whole block moves to the next line when it does not fit.
///
/// A wrapping row places a block by the size it asks for, but a nested horizontal layout asks for the rest of the row and then overflows it. So the block asks for the width it took in the previous pass, and a pass in which that width changed is laid out again.
fn wrap_block(ui: &mut Ui, id_salt: &str, add_contents: impl FnOnce(&mut Ui)) {
    let id = egui::Id::unique(("kybos-addons-filter-block", id_salt));
    let known = ui.ctx().data(|data| data.get_temp::<f32>(id));
    let width = known.unwrap_or_else(|| ui.available_width());
    let used = ui
        .allocate_ui(egui::vec2(width, size::CONTROL_S), |ui| {
            ui.horizontal(add_contents);
        })
        .response
        .rect
        .width();
    if known.is_none_or(|known| (known - used).abs() > 0.5) {
        ui.ctx().data_mut(|data| data.insert_temp(id, used));
        ui.ctx()
            .request_discard("an add-on filter changed its width");
    }
}

fn addon_row(ui: &mut Ui, t: &Strings, addon: &Addon, intent: &mut Intent) {
    let p = Palette::of(ui);
    let missing = addon.state == State::Missing;
    ui.horizontal(|ui| {
        // Truncated labels take all the width they are given, so the text column gets only what the actions leave; otherwise the actions land past the row's edge.
        let text_width = (ui.available_width() - ROW_ACTIONS_WIDTH - space::S4).max(0.0);
        ui.vertical(|ui| {
            ui.set_max_width(text_width);
            ui.spacing_mut().item_spacing.y = space::S1;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::S1 + 2.0;
                let ink = if missing { p.ink_3 } else { p.ink };
                let name = ui.label(Type::HeadingS.rich(&addon.name).color(ink));
                if let Some(description) = &addon.description {
                    name.on_hover_text(description);
                }
                if let Some(version) = &addon.version {
                    ui.label(Type::Data.rich(version).color(p.ink_2));
                }
                let (state, tone) = match addon.state {
                    State::Enabled => (t.badge_enabled, Tone::Success),
                    State::Disabled => (t.badge_disabled, Tone::Neutral),
                    State::Missing => (t.badge_missing, Tone::Danger),
                };
                widgets::badge(ui, state, tone);
                if addon.kind == Kind::Extension {
                    widgets::badge(ui, t.badge_extension, Tone::Info);
                }
                match addon.origin {
                    Origin::Bundled => {
                        widgets::badge(ui, t.badge_builtin, Tone::Neutral);
                    }
                    Origin::System => {
                        widgets::badge(ui, t.badge_system, Tone::Neutral);
                    }
                    Origin::User => {}
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S2;
                // Module names are case-sensitive identifiers, so they are not set in the uppercase label style.
                ui.add(egui::Label::new(Type::Data.rich(&addon.module).color(p.ink_3)).truncate());
                if let Some(author) = &addon.author {
                    ui.add(egui::Label::new(Type::Caption.rich(author).color(p.ink_2)).truncate());
                }
            });
            let location = addon.path.as_ref().map_or_else(
                || t.addons_not_installed.to_owned(),
                |path| path.display().to_string(),
            );
            ui.add(egui::Label::new(Type::Caption.rich(location).color(p.ink_3)).truncate());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S1;
            let copy = ui.add(IconButton::new(Icon::Copy, t.addons_copy).variant(Variant::Ghost));
            egui::Popup::menu(&copy).show(|ui| {
                for (format, label) in [
                    (LineFormat::Name, t.addons_copy_name),
                    (LineFormat::NameVersion, t.addons_copy_name_version),
                    (LineFormat::Path, t.addons_copy_path),
                ] {
                    let text = line(addon, format);
                    if ui
                        .add_enabled(text.is_some(), egui::Button::new(label))
                        .clicked()
                    {
                        intent.copy = text;
                    }
                }
            });
            let folder = addon.path.as_deref().map(containing_folder);
            let open = IconButton::new(Icon::Folder, t.action_open_folder)
                .variant(Variant::Ghost)
                .enabled(folder.is_some());
            if ui.add(open).clicked() {
                intent.open = folder;
            }
        });
    });
}

/// The folder to open for an add-on: the package folder itself, or the folder that holds a single-file add-on.
fn containing_folder(path: &Path) -> PathBuf {
    let single_file = path.extension().is_some_and(|ext| ext == "py");
    match path.parent() {
        Some(parent) if single_file => parent.to_path_buf(),
        _ => path.to_path_buf(),
    }
}

/// Figures shown above the list.
#[derive(Debug, Default, PartialEq, Eq)]
struct Totals {
    /// Add-ons with files, bundled ones included.
    installed: usize,
    enabled: usize,
    builtin: usize,
    missing: usize,
}

impl Totals {
    fn of(addons: &[Addon]) -> Self {
        addons.iter().fold(Self::default(), |mut totals, addon| {
            match addon.state {
                State::Enabled => {
                    totals.installed += 1;
                    totals.enabled += 1;
                }
                State::Disabled => totals.installed += 1,
                State::Missing => totals.missing += 1,
            }
            if addon.origin == Origin::Bundled {
                totals.builtin += 1;
            }
            totals
        })
    }
}

/// Add-ons that pass `filter`, in its order.
fn visible<'a>(addons: &'a [Addon], filter: &Filter) -> Vec<&'a Addon> {
    let needle = filter.search.trim().to_lowercase();
    let mut shown: Vec<&Addon> = addons
        .iter()
        .filter(|addon| {
            let builtin_hidden = !filter.show_builtin
                && addon.origin == Origin::Bundled
                && addon.state == State::Disabled;
            let state = match filter.state {
                StateFilter::All => true,
                StateFilter::Enabled => addon.state == State::Enabled,
                StateFilter::Disabled => addon.state == State::Disabled,
                StateFilter::Missing => addon.state == State::Missing,
            };
            let kind = match filter.kind {
                KindFilter::All => true,
                KindFilter::Legacy => addon.kind == Kind::Legacy,
                KindFilter::Extension => addon.kind == Kind::Extension,
            };
            !builtin_hidden && state && kind && (needle.is_empty() || matches(addon, &needle))
        })
        .collect();
    shown.sort_by_cached_key(|addon| sort_key(addon, filter.sort));
    shown
}

/// Returns `true` if the name, module or author contains `needle`, which must be lowercase.
fn matches(addon: &Addon, needle: &str) -> bool {
    [
        Some(addon.name.as_str()),
        Some(addon.module.as_str()),
        addon.author.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|text| text.to_lowercase().contains(needle))
}

/// Sort key: a group, a text to compare inside the group, then the name and the module to break ties.
fn sort_key(addon: &Addon, key: SortKey) -> (u8, String, String, String) {
    let name = addon.name.to_lowercase();
    let module = addon.module.clone();
    match key {
        SortKey::Name => (0, String::new(), name, module),
        SortKey::Author => match &addon.author {
            Some(author) => (0, author.to_lowercase(), name, module),
            None => (1, String::new(), name, module),
        },
        SortKey::State => {
            let group = match addon.state {
                State::Enabled => 0,
                State::Missing => 1,
                State::Disabled => 2,
            };
            (group, String::new(), name, module)
        }
    }
}

/// One line of a copy or an export; `None` when the add-on has no such value, e.g. no path because it is missing.
fn line(addon: &Addon, format: LineFormat) -> Option<String> {
    match format {
        LineFormat::Name => Some(addon.name.clone()),
        LineFormat::NameVersion => Some(match &addon.version {
            Some(version) => format!("{} {version}", addon.name),
            None => addon.name.clone(),
        }),
        LineFormat::Path => addon.path.as_ref().map(|path| path.display().to_string()),
    }
}

/// Contents of an exported list: one line per add-on and a final line break.
fn export_text(lines: &[String]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addon(module: &str, name: &str, state: State, origin: Origin, kind: Kind) -> Addon {
        Addon {
            module: module.to_owned(),
            name: name.to_owned(),
            version: None,
            author: None,
            description: None,
            category: None,
            kind,
            origin,
            state,
            repo: None,
            path: Some(PathBuf::from(format!("/addons/{module}"))),
        }
    }

    fn sample() -> Vec<Addon> {
        let mut tool = addon(
            "tool",
            "Zeta Tool",
            State::Enabled,
            Origin::User,
            Kind::Legacy,
        );
        tool.version = Some("1.2.3".into());
        tool.author = Some("Bob".into());
        let mut ext = addon(
            "bl_ext.blender_org.alpha",
            "alpha extension",
            State::Disabled,
            Origin::User,
            Kind::Extension,
        );
        ext.author = Some("alice".into());
        let mut gone = addon("gone", "Gone", State::Missing, Origin::User, Kind::Legacy);
        gone.path = None;
        vec![
            tool,
            ext,
            gone,
            addon(
                "cycles",
                "Cycles",
                State::Enabled,
                Origin::Bundled,
                Kind::Legacy,
            ),
            addon(
                "io_x",
                "Import X",
                State::Disabled,
                Origin::Bundled,
                Kind::Legacy,
            ),
        ]
    }

    fn modules(list: &[&Addon]) -> Vec<String> {
        list.iter().map(|a| a.module.clone()).collect()
    }

    #[test]
    fn disabled_built_in_add_ons_are_hidden_by_default() {
        let addons = sample();
        let shown = visible(&addons, &Filter::default());
        assert_eq!(
            modules(&shown),
            ["bl_ext.blender_org.alpha", "cycles", "gone", "tool"]
        );
        let all = visible(
            &addons,
            &Filter {
                show_builtin: true,
                ..Filter::default()
            },
        );
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn filters_combine() {
        let addons = sample();
        let enabled = Filter {
            state: StateFilter::Enabled,
            ..Filter::default()
        };
        assert_eq!(modules(&visible(&addons, &enabled)), ["cycles", "tool"]);
        let missing = Filter {
            state: StateFilter::Missing,
            ..Filter::default()
        };
        assert_eq!(modules(&visible(&addons, &missing)), ["gone"]);
        let extensions = Filter {
            kind: KindFilter::Extension,
            ..Filter::default()
        };
        assert_eq!(
            modules(&visible(&addons, &extensions)),
            ["bl_ext.blender_org.alpha"]
        );
        let search = Filter {
            search: "  ALICE ".into(),
            ..Filter::default()
        };
        assert_eq!(
            modules(&visible(&addons, &search)),
            ["bl_ext.blender_org.alpha"]
        );
        let by_module = Filter {
            search: "cyc".into(),
            ..Filter::default()
        };
        assert_eq!(modules(&visible(&addons, &by_module)), ["cycles"]);
    }

    #[test]
    fn sorting_by_author_and_state() {
        let addons = sample();
        let by_author = Filter {
            sort: SortKey::Author,
            ..Filter::default()
        };
        assert_eq!(
            modules(&visible(&addons, &by_author)),
            ["bl_ext.blender_org.alpha", "tool", "cycles", "gone"]
        );
        let by_state = Filter {
            sort: SortKey::State,
            ..Filter::default()
        };
        assert_eq!(
            modules(&visible(&addons, &by_state)),
            ["cycles", "tool", "gone", "bl_ext.blender_org.alpha"]
        );
    }

    #[test]
    fn lines_for_copy_and_export() {
        let addons = sample();
        let tool = &addons[0];
        assert_eq!(line(tool, LineFormat::Name).as_deref(), Some("Zeta Tool"));
        assert_eq!(
            line(tool, LineFormat::NameVersion).as_deref(),
            Some("Zeta Tool 1.2.3")
        );
        assert_eq!(
            line(&addons[3], LineFormat::NameVersion).as_deref(),
            Some("Cycles")
        );
        assert_eq!(
            line(tool, LineFormat::Path),
            Some(PathBuf::from("/addons/tool").display().to_string())
        );
        assert_eq!(line(&addons[2], LineFormat::Path), None);
        assert_eq!(export_text(&["a".into(), "b".into()]), "a\nb\n");
    }

    #[test]
    fn totals_count_states_and_built_in_add_ons() {
        assert_eq!(
            Totals::of(&sample()),
            Totals {
                installed: 4,
                enabled: 2,
                builtin: 2,
                missing: 1,
            }
        );
    }

    #[test]
    fn the_folder_of_a_single_file_add_on_is_its_parent() {
        assert_eq!(
            containing_folder(Path::new("/addons/tool.py")),
            PathBuf::from("/addons")
        );
        assert_eq!(
            containing_folder(Path::new("/addons/package")),
            PathBuf::from("/addons/package")
        );
    }

    #[test]
    fn a_report_is_taken_only_for_the_scan_in_flight() {
        let mut view = AddonsView::default();
        let build = BuildId("4.2.3-windows-x64".to_owned());
        assert!(view.needs_scan(&build));
        view.pending = Some((2, build.clone()));
        assert!(!view.needs_scan(&build));
        let report = Report {
            addons: Vec::new(),
            prefs_path: None,
            prefs: PrefsState::Missing,
        };
        view.on_report(1, report.clone());
        assert!(view.report.is_none());
        view.on_report(2, report);
        assert!(view.pending.is_none());
        assert!(view.report.is_some());
        assert!(!view.needs_scan(&build));
        view.invalidate();
        assert!(view.needs_scan(&build));
    }

    #[test]
    fn rows_stay_within_the_list_width() {
        let ctx = egui::Context::default();
        kybos_ui::install(&ctx);
        let mut long = addon(
            "bl_ext.blender_org.quick_lighting_environment",
            "QLE (Quick Lighting Environment)",
            State::Enabled,
            Origin::User,
            Kind::Extension,
        );
        long.version = Some("1.8.0".into());
        long.author = Some("don1138".into());
        long.path = Some(PathBuf::from(
            "C:/Users/someone/AppData/Roaming/Blender Foundation/Blender/4.5/extensions/blender_org/quick_lighting_environment",
        ));
        let short = addon("tool", "Tool", State::Disabled, Origin::User, Kind::Legacy);
        let rows = [&long, &short, &long, &long, &short];
        let width = 600.0;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let mut used = egui::Rect::NOTHING;
        let mut intent = Intent::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.allocate_ui(egui::vec2(width, screen.height()), |ui| {
                    ui.set_max_width(width);
                    for addon in rows {
                        addon_row(ui, &crate::i18n::EN, addon, &mut intent);
                    }
                    used = ui.min_rect();
                });
            },
        );
        // There is no renderer to upload the font atlas to.
        output.textures_delta.clear();
        assert!(
            used.width() <= width,
            "rows take {} of a {width} wide list",
            used.width()
        );
    }

    #[test]
    fn the_filter_bar_wraps_instead_of_overflowing() {
        let ctx = egui::Context::default();
        kybos_ui::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        // Roughly the page width in the smallest and in the default window.
        for width in [560.0, 830.0] {
            let mut filter = Filter::default();
            let mut used = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    ui.allocate_ui(egui::vec2(width, screen.height()), |ui| {
                        ui.set_max_width(width);
                        filter_bar(ui, &crate::i18n::RU, &mut filter);
                        used = ui.min_rect();
                    });
                },
            );
            output.textures_delta.clear();
            assert!(
                used.width() <= width,
                "the filter bar takes {} of {width}",
                used.width()
            );
        }
    }
}
