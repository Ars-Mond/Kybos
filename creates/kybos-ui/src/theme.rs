//! egui styles for the DATUM light and dark themes.
//!
//! Surfaces are flat: no shadows, no gradients. Depth is shown with an edge: resting bodies are `plate` with a `line` seam, floating bodies are `plate_raised` with an `ink` edge. Control boundaries use `line_strong`, hover steps the fill one surface, and selection uses the signal fill.

use egui::style::{Selection, WidgetVisuals, Widgets};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle, Theme,
    ThemePreference, Vec2, Visuals,
};

use crate::fonts::Type;
use crate::tokens::{OPACITY_DISABLED, Palette, border, radius, space};

/// Installs both theme styles into `ctx`.
pub fn install(ctx: &egui::Context) {
    ctx.set_style_of(Theme::Light, style(Palette::for_dark_mode(false), false));
    ctx.set_style_of(Theme::Dark, style(Palette::for_dark_mode(true), true));
}

/// Selects the theme: follow the system, light or dark.
pub fn apply(ctx: &egui::Context, preference: ThemePreference) {
    ctx.set_theme(preference);
}

fn widget(fill: Color32, stroke: Stroke, fg: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: stroke,
        corner_radius: CornerRadius::same(radius::PART),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

/// Builds the egui style of one theme.
#[must_use]
pub fn style(p: &Palette, dark: bool) -> Style {
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.dark_mode = dark;
    visuals.override_text_color = None;
    visuals.widgets = Widgets {
        noninteractive: widget(p.plate, Stroke::new(border::SEAM, p.line), p.ink),
        inactive: widget(p.plate, Stroke::new(border::SEAM, p.line_strong), p.ink),
        hovered: widget(p.well, Stroke::new(border::SEAM, p.ink), p.ink),
        active: widget(p.well, Stroke::new(border::SEAM, p.ink), p.ink),
        open: widget(p.well, Stroke::new(border::SEAM, p.ink), p.ink),
    };
    visuals.selection = Selection {
        bg_fill: p.signal_soft,
        stroke: Stroke::new(border::SEAM, p.ink),
    };
    visuals.hyperlink_color = p.ink;
    visuals.faint_bg_color = p.plate;
    visuals.extreme_bg_color = p.plate;
    visuals.text_edit_bg_color = Some(p.plate);
    visuals.code.bg_color = p.well;
    visuals.code.corner_radius = CornerRadius::same(radius::LABEL);
    visuals.warn_fg_color = p.warning_ink;
    visuals.error_fg_color = p.danger_ink;
    visuals.window_corner_radius = CornerRadius::same(radius::BODY);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.window_fill = p.plate_raised;
    visuals.window_stroke = Stroke::new(border::SEAM, p.ink);
    visuals.menu_corner_radius = CornerRadius::same(radius::BODY);
    visuals.panel_fill = p.canvas;
    visuals.grid.striped = false;
    visuals.table.striped = false;
    visuals.indent_has_left_vline = false;
    visuals.disabled_alpha = OPACITY_DISABLED;
    visuals.text_cursor.stroke = Stroke::new(border::EDGE, p.ink);

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.text_styles = [
        (TextStyle::Small, Type::Caption.font()),
        (TextStyle::Body, Type::BodyS.font()),
        (TextStyle::Button, Type::Control.font()),
        (TextStyle::Heading, Type::HeadingM.font()),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(space::S2, space::S2);
    style.spacing.button_padding = Vec2::new(space::S3, space::S1 + 2.0);
    style.spacing.interact_size = Vec2::new(40.0, 28.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.icon_width = 18.0;
    style.spacing.icon_width_inner = 10.0;
    style.spacing.combo_height = 320.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.interaction.selectable_labels = false;
    // Hover and press answer in 120 ms, per the motion tokens.
    style.animation_time = 0.12;
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_are_flat_and_mode_aware() {
        let light = style(Palette::for_dark_mode(false), false);
        let dark = style(Palette::for_dark_mode(true), true);
        assert!(!light.visuals.dark_mode);
        assert!(dark.visuals.dark_mode);
        assert_eq!(light.visuals.window_shadow, Shadow::NONE);
        assert_eq!(light.visuals.panel_fill, crate::tokens::LIGHT.canvas);
        assert_eq!(dark.visuals.panel_fill, crate::tokens::DARK.canvas);
    }
}
