//! Running page: Blender processes grouped by build.

use egui::{Align, Id, Layout, Ui};
use kybos_core::time::now_unix;
use kybos_core::{InstalledBuild, RunningInstance};
use kybos_ui::tokens::space;
use kybos_ui::widgets::{
    self, Button, Confirm, ControlSize, DialogResult, IconButton, Strip, Variant,
};
use kybos_ui::{Icon, Palette, Tone, Type};

use super::{Action, KybosApp, separator};
use crate::format::{self, fill};
use crate::i18n::Strings;

/// State of the running page between frames.
#[derive(Default)]
pub(super) struct RunningView {
    /// Process waiting for confirmation to stop, with its build name.
    stop: Option<(u32, String)>,
}

impl KybosApp {
    pub(super) fn running_page(&mut self, ui: &mut Ui) {
        let t = self.t;
        widgets::page_header(ui, t.running_title, t.running_description);
        ui.add_space(space::S8);
        if self.running.is_empty() {
            widgets::body(ui, None, space::S6, |ui| {
                widgets::empty_state(
                    ui,
                    Icon::Bolt,
                    t.running_empty_title,
                    t.running_empty_text,
                    |_| {},
                );
            });
            return;
        }
        let groups: Vec<(InstalledBuild, Vec<RunningInstance>)> = self
            .library
            .sorted()
            .into_iter()
            .filter_map(|build| {
                let instances: Vec<RunningInstance> = self
                    .running
                    .iter()
                    .filter(|r| r.build == build.id)
                    .cloned()
                    .collect();
                (!instances.is_empty()).then(|| (build.clone(), instances))
            })
            .collect();
        let now = now_unix();
        for (build, instances) in groups {
            let name = build.display_name();
            let count = fill(
                t.running_instances,
                &[("count", &instances.len().to_string())],
            );
            let head = Strip {
                left: &name,
                right: Some(&count),
                tone: Tone::Success,
            };
            widgets::body(ui, Some(head), space::S4, |ui| {
                let p = Palette::of(ui);
                for (index, instance) in instances.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(space::S2);
                        separator(ui);
                        ui.add_space(space::S2);
                    }
                    ui.horizontal(|ui| {
                        ui.label(Type::Label.rich("PID").color(p.ink_3));
                        ui.label(Type::Data.rich(instance.pid.to_string()).color(p.ink));
                        ui.add_space(space::S4);
                        ui.label(Type::Label.rich(t.running_uptime).color(p.ink_3));
                        let uptime = duration(t, now.saturating_sub(instance.started_at));
                        ui.label(Type::Data.rich(uptime).color(p.ink));
                        ui.add_space(space::S4);
                        ui.label(Type::Label.rich(t.running_memory).color(p.ink_3));
                        ui.label(Type::Data.rich(format::bytes(instance.memory)).color(p.ink));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let stop = Button::ghost(t.action_stop)
                                .icon(Icon::Stop)
                                .size(ControlSize::Small);
                            // The facts do not wrap, so a row too narrow for the labelled button shows only its icon instead of covering them.
                            let stopped = if stop.width(ui) <= ui.available_width() {
                                ui.add(stop)
                            } else {
                                let icon = IconButton::new(Icon::Stop, t.action_stop)
                                    .variant(Variant::Ghost)
                                    .size(ControlSize::Small);
                                ui.add(icon)
                            };
                            if stopped.clicked() {
                                self.running_view.stop = Some((instance.pid, name.clone()));
                            }
                        });
                    });
                }
            });
            ui.add_space(space::S4);
        }
    }

    pub(super) fn running_dialogs(&mut self, ctx: &egui::Context) {
        let t = self.t;
        let Some((pid, name)) = &self.running_view.stop else {
            return;
        };
        let pid = *pid;
        let body = fill(t.stop_body, &[("name", name), ("pid", &pid.to_string())]);
        let result = widgets::confirm_dialog(
            ctx,
            Id::unique("kybos-stop-process"),
            Confirm {
                title: t.stop_title,
                body: &body,
                confirm: t.action_stop,
                cancel: t.action_cancel,
                danger: true,
            },
        );
        match result {
            DialogResult::Open => {}
            DialogResult::Confirmed => {
                self.actions.push(Action::Terminate(pid));
                self.running_view.stop = None;
            }
            DialogResult::Cancelled => self.running_view.stop = None,
        }
    }
}

/// Formats an uptime in hours and minutes.
fn duration(t: &Strings, seconds: u64) -> String {
    let minutes = seconds / 60;
    let hours = minutes / 60;
    if hours > 0 {
        fill(
            t.duration_hours,
            &[
                ("h", &hours.to_string()),
                ("m", &format!("{:02}", minutes % 60)),
            ],
        )
    } else if minutes > 0 {
        fill(t.duration_minutes, &[("m", &minutes.to_string())])
    } else {
        t.duration_moment.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use kybos_core::{Arch, BuildId, BuildSource, Os, Target, Version};

    use super::*;
    use crate::app::testing::{draw, page_width};
    use crate::i18n;

    #[test]
    fn durations_use_hours_and_minutes() {
        let t = i18n::strings(kybos_core::Language::English);
        assert_eq!(duration(t, 30), t.duration_moment);
        assert_eq!(duration(t, 5 * 60), "5 min");
        assert_eq!(duration(t, 2 * 3600 + 7 * 60), "2 h 07 min");
    }

    #[test]
    fn process_rows_fit_the_page_without_overlaps() {
        let build = InstalledBuild {
            id: BuildId("studio".to_owned()),
            version: Version::new(4, 5, 3),
            target: Target {
                os: Os::Linux,
                arch: Arch::X64,
            },
            path: PathBuf::from("/opt/blender/4.5"),
            label: None,
            favorite: false,
            launch: None,
            source: BuildSource::Imported,
            installed_at: 0,
        };
        let now = now_unix();
        // Long facts: a seven-digit PID, as Linux hands out by default, a session of several days and a heavy scene.
        let instances = [
            (1_234_567, 99 * 3600 + 59 * 60, 25_123_456_789),
            (812, 61, 1_000),
        ];
        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            for window in [1180.0, 900.0] {
                let ctx = egui::Context::default();
                kybos_ui::install(&ctx);
                let mut app = KybosApp::for_tests(&ctx);
                app.t = t;
                app.library.builds = vec![build.clone()];
                app.running = instances
                    .iter()
                    .map(|&(pid, uptime, memory)| RunningInstance {
                        pid,
                        build: build.id.clone(),
                        started_at: now - uptime,
                        memory,
                    })
                    .collect();
                let width = page_width(window);
                let drawn = draw(&ctx, width, |ui| app.running_page(ui));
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
}
