//! Dialog for editing launch options of a build or the defaults.

use egui::{Align, CornerRadius, Frame, Id, Layout, Margin, Ui};
use kybos_core::launch::split_args;
use kybos_core::{BuildId, EnvVar, GpuBackend, LaunchOptions};
use kybos_ui::tokens::{radius, space};
use kybos_ui::widgets::{self, Button, ControlSize, IconButton, Variant};
use kybos_ui::{Icon, Palette, Type};

use crate::i18n::Strings;

/// Width of the dialog's contents.
const WIDTH: f32 = 600.0;

/// Result of showing the editor for one frame.
pub(super) enum EditorOutcome {
    /// Still open.
    Open,
    /// Closed without saving.
    Cancelled,
    /// Saved: `options` is `None` when a build should follow the defaults.
    Saved {
        build: Option<BuildId>,
        options: Option<LaunchOptions>,
    },
}

/// Open launch options dialog.
pub(super) struct LaunchEditor {
    build: Option<BuildId>,
    title: String,
    use_defaults: bool,
    options: LaunchOptions,
}

impl LaunchEditor {
    /// Opens the editor for `build`, or for the defaults when `build` is `None`.
    pub(super) fn new(
        build: Option<BuildId>,
        title: String,
        options: Option<LaunchOptions>,
        defaults: &LaunchOptions,
    ) -> Self {
        Self {
            use_defaults: build.is_some() && options.is_none(),
            build,
            title,
            options: options.unwrap_or_else(|| defaults.clone()),
        }
    }

    /// Draws the dialog.
    pub(super) fn show(&mut self, ctx: &egui::Context, t: &Strings) -> EditorOutcome {
        let p = Palette::of_ctx(ctx);
        let mut outcome = EditorOutcome::Open;
        let args_error = split_args(&self.options.extra_args).is_err();
        let modal = egui::Modal::new(Id::unique("kybos-launch-editor"))
            .frame(widgets::raised_frame(p))
            .backdrop_color(p.scrim)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.label(Type::DisplayS.rich(t.editor_title).color(p.ink));
                ui.label(Type::Label.rich(&self.title).color(p.ink_3));
                ui.add_space(space::S4);
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.6)
                    .show(ui, |ui| {
                        if self.build.is_some() {
                            widgets::switch_row(
                                ui,
                                &mut self.use_defaults,
                                t.editor_use_defaults,
                                Some(t.editor_use_defaults_help),
                            );
                            ui.add_space(space::S4);
                        }
                        ui.add_enabled_ui(!self.use_defaults, |ui| self.fields(ui, t, args_error));
                    });
                ui.add_space(space::S4);
                preview_frame(ui, &command_preview(&self.options));
                ui.add_space(space::S5);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save =
                        Button::primary(t.action_save).enabled(self.use_defaults || !args_error);
                    if ui.add(save).clicked() {
                        outcome = EditorOutcome::Saved {
                            build: self.build.clone(),
                            options: (!self.use_defaults).then(|| self.cleaned()),
                        };
                    }
                    if ui.add(Button::ghost(t.action_cancel)).clicked() {
                        outcome = EditorOutcome::Cancelled;
                    }
                });
            });
        if matches!(outcome, EditorOutcome::Open) && modal.should_close() {
            outcome = EditorOutcome::Cancelled;
        }
        outcome
    }

    fn fields(&mut self, ui: &mut Ui, t: &Strings, args_error: bool) {
        let options = &mut self.options;
        widgets::checkbox(ui, &mut options.factory_startup, t.option_factory_startup);
        if cfg!(windows) {
            widgets::checkbox(ui, &mut options.show_console, t.option_show_console);
        }
        widgets::checkbox(ui, &mut options.debug, t.option_debug);
        ui.add_space(space::S3);
        widgets::field(ui, t.option_gpu_backend, None, None, |ui| {
            let mut choices = vec![
                (GpuBackend::Auto, t.option_gpu_auto),
                (GpuBackend::OpenGl, "OpenGL"),
            ];
            if cfg!(target_os = "macos") {
                choices.push((GpuBackend::Metal, "Metal"));
            } else {
                choices.push((GpuBackend::Vulkan, "Vulkan"));
            }
            widgets::segmented(ui, &mut options.gpu_backend, &choices);
        });
        ui.add_space(space::S3);
        widgets::field(
            ui,
            t.option_app_template,
            Some(t.option_app_template_help),
            None,
            |ui| {
                widgets::text_field(ui, &mut options.app_template, "");
            },
        );
        ui.add_space(space::S3);
        widgets::field(ui, t.option_python_script, None, None, |ui| {
            ui.horizontal(|ui| {
                let browse = Button::ghost(t.action_browse).size(ControlSize::Small);
                // A text field takes all the width it is given, so it gets only what the button leaves; otherwise the button lands past the dialog's edge and widens it.
                let field_width =
                    (ui.available_width() - browse.width(ui) - ui.spacing().item_spacing.x)
                        .max(0.0);
                ui.scope(|ui| {
                    ui.set_max_width(field_width);
                    widgets::text_field(ui, &mut options.python_script, "");
                });
                if ui.add(browse).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Python", &["py"])
                        .pick_file()
                {
                    options.python_script = path.display().to_string();
                }
            });
        });
        ui.add_space(space::S3);
        let error = args_error.then_some(t.option_extra_args_error);
        widgets::field(
            ui,
            t.option_extra_args,
            Some(t.option_extra_args_help),
            error,
            |ui| {
                widgets::text_field(ui, &mut options.extra_args, "--python-use-system-env");
            },
        );
        ui.add_space(space::S4);
        super::section_label(ui, t.option_env);
        ui.add_space(space::S2);
        let mut remove = None;
        for (index, var) in options.env.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                widgets::switch(ui, &mut var.enabled);
                ui.add_sized(
                    [160.0, 28.0],
                    egui::TextEdit::singleline(&mut var.key)
                        .hint_text(t.option_env_key)
                        .font(Type::Data.font()),
                );
                ui.add_sized(
                    [280.0, 28.0],
                    egui::TextEdit::singleline(&mut var.value)
                        .hint_text(t.option_env_value)
                        .font(Type::Data.font()),
                );
                let delete = IconButton::new(Icon::Trash, t.action_remove)
                    .variant(Variant::Ghost)
                    .size(ControlSize::Small);
                if ui.add(delete).clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove
            && index < options.env.len()
        {
            options.env.remove(index);
        }
        if ui
            .add(
                Button::ghost(t.action_add_variable)
                    .icon(Icon::Plus)
                    .size(ControlSize::Small),
            )
            .clicked()
        {
            options.env.push(EnvVar {
                key: String::new(),
                value: String::new(),
                enabled: true,
            });
        }
    }

    /// Options with empty environment rows dropped and text fields trimmed.
    fn cleaned(&self) -> LaunchOptions {
        let mut options = self.options.clone();
        options.env.retain(|v| !v.key.trim().is_empty());
        options.app_template = options.app_template.trim().to_owned();
        options.python_script = options.python_script.trim().to_owned();
        options
    }
}

/// The command line the options produce, for display.
pub(super) fn command_preview(options: &LaunchOptions) -> String {
    match options.arguments(&[]) {
        Ok(args) => {
            let mut line = String::from("blender");
            for arg in args {
                line.push(' ');
                if arg.contains(char::is_whitespace) || arg.is_empty() {
                    line.push('"');
                    line.push_str(&arg);
                    line.push('"');
                } else {
                    line.push_str(&arg);
                }
            }
            line
        }
        Err(_) => String::from("blender …"),
    }
}

/// Shows a command line in a well.
pub(super) fn preview_frame(ui: &mut Ui, command: &str) {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.well)
        .corner_radius(CornerRadius::same(radius::PART))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(Type::Data.rich(command).color(p.ink)).wrap());
        });
}

#[cfg(test)]
mod tests {
    use egui::Rect;

    use super::*;
    use crate::app::testing::draw;
    use crate::i18n;

    #[test]
    fn fields_stay_within_the_dialog() {
        let options = LaunchOptions {
            python_script: "D:/Studio/Pipeline/startup/render_farm_setup.py".to_owned(),
            env: vec![EnvVar {
                key: "BLENDER_USER_SCRIPTS".to_owned(),
                value: "D:/Studio/Pipeline/blender/scripts".to_owned(),
                enabled: true,
            }],
            ..LaunchOptions::default()
        };
        let mut problems = Vec::new();
        for (language, t) in [("English", &i18n::EN), ("Russian", &i18n::RU)] {
            let ctx = egui::Context::default();
            kybos_ui::install(&ctx);
            let mut editor = LaunchEditor::new(
                Some(BuildId("studio".to_owned())),
                "Blender 4.5.3".to_owned(),
                Some(options.clone()),
                &LaunchOptions::default(),
            );
            // The dialog is measured in a pass of its own the first time it is shown.
            for _ in 0..2 {
                draw(&ctx, 800.0, |ui| {
                    editor.show(ui.ctx(), t);
                });
            }
            let frame = widgets::raised_frame(Palette::of_ctx(&ctx));
            let expected = WIDTH + frame.total_margin().sum().x;
            // The backdrop and the dialog's area cover the whole screen.
            let screen = ctx.content_rect();
            let width = ctx.viewport(|viewport| {
                viewport
                    .prev_pass
                    .widgets
                    .layers()
                    .filter(|(layer, _)| layer.order == egui::Order::Foreground)
                    .flat_map(|(_, rects)| rects)
                    .map(|w| w.rect)
                    .filter(|rect| rect.is_positive() && *rect != screen)
                    .fold(Rect::NOTHING, Rect::union)
                    .width()
            });
            if width > expected + 0.5 {
                problems.push(format!(
                    "{language}: the dialog is {width} wide instead of {expected}"
                ));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn preview_quotes_arguments_with_spaces() {
        let options = LaunchOptions {
            factory_startup: true,
            app_template: "Video Editing".to_owned(),
            ..LaunchOptions::default()
        };
        assert_eq!(
            command_preview(&options),
            "blender --factory-startup --app-template \"Video Editing\""
        );
    }

    #[test]
    fn builds_without_options_follow_the_defaults() {
        let defaults = LaunchOptions {
            debug: true,
            ..LaunchOptions::default()
        };
        let editor = LaunchEditor::new(
            Some(BuildId("a".to_owned())),
            String::new(),
            None,
            &defaults,
        );
        assert!(editor.use_defaults);
        assert!(editor.options.debug);
        let editor = LaunchEditor::new(
            None,
            String::new(),
            Some(LaunchOptions::default()),
            &defaults,
        );
        assert!(!editor.use_defaults);
    }
}
