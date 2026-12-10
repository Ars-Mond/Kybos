//! Catalog page: release series and releases from download.blender.org.

use std::collections::BTreeMap;

use egui::{Align, Layout, Ui};
use kybos_core::lts::{KNOWN_LTS, is_lts};
use kybos_core::{Release, Series, Stage, Target};
use kybos_ui::tokens::space;
use kybos_ui::widgets::{self, Button, ControlSize, IconButton, Strip, Variant};
use kybos_ui::{Icon, Palette, Tone, Type};

use super::{Action, KybosApp, separator};
use crate::format::{self, fill};

/// Data that arrives from the network.
#[derive(Default)]
pub(super) enum Loadable<T> {
    /// Not requested yet.
    #[default]
    Idle,
    /// Request in flight.
    Loading,
    /// Loaded.
    Ready(T),
    /// The request failed with this message.
    Failed(String),
}

impl<T> From<Result<T, String>> for Loadable<T> {
    fn from(result: Result<T, String>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(err) => Self::Failed(err),
        }
    }
}

/// State of the catalog page between frames.
#[derive(Default)]
pub(super) struct CatalogView {
    series: Loadable<Vec<Series>>,
    selected: Option<Series>,
    releases: BTreeMap<Series, Loadable<Vec<Release>>>,
}

impl CatalogView {
    pub(super) fn on_series(&mut self, result: Result<Vec<Series>, String>) {
        self.series = result.into();
        if self.selected.is_none()
            && let Loadable::Ready(list) = &self.series
        {
            self.selected = list.first().copied();
        }
    }

    pub(super) fn on_releases(&mut self, series: Series, result: Result<Vec<Release>, String>) {
        self.releases.insert(series, result.into());
    }

    fn reload(&mut self) {
        self.series = Loadable::Idle;
        self.releases.clear();
    }
}

/// Whether a series is older than 2.80, the first release of the current interface.
fn is_legacy(series: Series) -> bool {
    series.major < 2 || (series.major == 2 && series.minor < 80)
}

impl KybosApp {
    pub(super) fn catalog_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        let p = Palette::of(ui);
        if matches!(self.catalog.series, Loadable::Idle) {
            self.catalog.series = Loadable::Loading;
            self.services.fetch_series();
        }
        if let Some(series) = self.catalog.selected
            && !self.catalog.releases.contains_key(&series)
        {
            self.catalog.releases.insert(series, Loadable::Loading);
            self.services.fetch_releases(series);
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| widgets::page_header(ui, t.catalog_title, t.catalog_description));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let refresh =
                    IconButton::new(Icon::Refresh, t.action_refresh).variant(Variant::Ghost);
                if ui.add(refresh).clicked() {
                    self.catalog.reload();
                }
            });
        });
        ui.add_space(space::S8);
        let series = match &self.catalog.series {
            Loadable::Idle | Loadable::Loading => {
                ui.label(Type::Label.rich(t.catalog_loading).color(p.ink_3));
                ui.add_space(space::S2);
                widgets::progress_bar(ui, None);
                return;
            }
            Loadable::Failed(err) => {
                let text = fill(t.catalog_error, &[("error", err)]);
                if widgets::banner(ui, Tone::Danger, &text, Some(t.action_retry))
                    .is_some_and(|r| r.clicked())
                {
                    self.catalog.reload();
                }
                return;
            }
            Loadable::Ready(list) => list
                .iter()
                .copied()
                .filter(|s| self.settings.show_legacy_releases || !is_legacy(*s))
                .collect::<Vec<_>>(),
        };
        super::section_label(ui, t.catalog_series);
        ui.add_space(space::S2);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(space::S1 + 2.0, space::S1 + 2.0);
            for s in &series {
                let selected = self.catalog.selected == Some(*s);
                let mut text = Type::Data.rich(s.to_string());
                if KNOWN_LTS.contains(s) || self.settings.extra_lts.contains(s) {
                    text = Type::Data.rich(format!("{s} LTS"));
                }
                if ui.selectable_label(selected, text).clicked() {
                    self.catalog.selected = Some(*s);
                }
            }
        });
        ui.add_space(space::S6);
        let Some(selected) = self.catalog.selected else {
            return;
        };
        match self.catalog.releases.get(&selected) {
            None | Some(Loadable::Idle | Loadable::Loading) => {
                widgets::progress_bar(ui, None);
            }
            Some(Loadable::Failed(err)) => {
                let text = fill(t.catalog_error, &[("error", err)]);
                if widgets::banner(ui, Tone::Danger, &text, Some(t.action_retry))
                    .is_some_and(|r| r.clicked())
                {
                    self.catalog.releases.remove(&selected);
                }
            }
            Some(Loadable::Ready(releases)) => {
                let releases = releases.clone();
                self.releases_body(ui, selected, &releases);
            }
        }
    }

    fn releases_body(&mut self, ui: &mut Ui, series: Series, releases: &[Release]) {
        let t = self.t;
        let host = Target::host();
        let latest_patch = releases
            .iter()
            .filter(|r| r.version.is_stable())
            .map(|r| r.version.patch)
            .max();
        let lts = is_lts(series, latest_patch, &self.settings.extra_lts);
        let left = fill(t.catalog_series_title, &[("series", &series.to_string())]);
        let count = fill(
            t.catalog_release_count,
            &[("count", &releases.len().to_string())],
        );
        let head = Strip {
            left: &left,
            right: Some(if lts { "LTS" } else { &count }),
            tone: Tone::Inverse,
        };
        widgets::body(ui, Some(head), space::S4, |ui| {
            let p = Palette::of(ui);
            if releases.is_empty() {
                ui.label(Type::BodyS.rich(t.catalog_no_releases).color(p.ink_2));
            }
            for (index, release) in releases.iter().enumerate() {
                if index > 0 {
                    ui.add_space(space::S2);
                    separator(ui);
                    ui.add_space(space::S2);
                }
                let artifact = release.artifact_for(host);
                let installed = self.library.builds.iter().any(|b| {
                    b.version == release.version && b.target.os == host.os && b.is_present()
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = space::S1;
                        ui.horizontal(|ui| {
                            ui.label(
                                Type::HeadingS
                                    .rich(format!("Blender {}", release.version))
                                    .color(p.ink),
                            );
                            if let Stage::ReleaseCandidate(_) = release.version.stage {
                                widgets::badge(ui, "RC", Tone::Warning);
                            }
                            if installed {
                                widgets::badge(ui, t.badge_installed, Tone::Neutral);
                            }
                        });
                        match artifact {
                            Some(artifact) => {
                                let mut facts = vec![artifact.target.to_string()];
                                if let Some(size) = artifact.size {
                                    facts.push(format::bytes(size));
                                }
                                if let Some(published) = &artifact.published {
                                    facts.push(published.clone());
                                }
                                ui.label(Type::Label.rich(facts.join("  ·  ")).color(p.ink_3));
                            }
                            None => {
                                ui.label(Type::Caption.rich(t.catalog_no_build).color(p.ink_3));
                            }
                        }
                    });
                    let Some(artifact) = artifact else {
                        return;
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.is_installing(release.version, artifact.target) {
                            widgets::badge(ui, t.badge_installing, Tone::Neutral);
                            return;
                        }
                        let to_folder = IconButton::new(Icon::Folder, t.action_install_to)
                            .variant(Variant::Ghost)
                            .enabled(!installed);
                        if ui.add(to_folder).clicked() {
                            self.actions.push(Action::Install {
                                version: release.version,
                                artifact: artifact.clone(),
                                checksum_url: release.checksum_url.clone(),
                                choose_folder: true,
                            });
                        }
                        let install = Button::new(t.action_install)
                            .icon(Icon::Download)
                            .size(ControlSize::Small)
                            .enabled(!installed);
                        if ui.add(install).clicked() {
                            self.actions.push(Action::Install {
                                version: release.version,
                                artifact: artifact.clone(),
                                checksum_url: release.checksum_url.clone(),
                                choose_folder: false,
                            });
                        }
                    });
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_series_end_at_2_79() {
        assert!(is_legacy(Series {
            major: 2,
            minor: 79
        }));
        assert!(!is_legacy(Series {
            major: 2,
            minor: 80
        }));
        assert!(!is_legacy(Series { major: 4, minor: 2 }));
    }
}
