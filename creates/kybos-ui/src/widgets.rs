//! DATUM components for egui.
//!
//! Every control has all of its states and no two look alike: hover steps the fill one surface (`plate` to `well`, `signal` to `signal_hover`), pressed moves 1 px down, selection uses the signal fill with `on_signal` content at a heavier weight, disabled is drawn at [`OPACITY_DISABLED`], and keyboard focus shows a 2 px ink outline inside a 6 px signal halo.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, FontSelection, Frame,
    Galley, Id, InnerResponse, Layout, Margin, Pos2, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextEdit, TextWrapMode, Ui, Vec2, Widget, WidgetInfo, WidgetText, pos2, vec2,
};

use crate::fonts::{TEXT_SEMIBOLD, Type};
use crate::icons::{self, Icon};
use crate::tokens::{OPACITY_DISABLED, Palette, Tone, border, radius, size, space};

/// Fades a colour for disabled controls.
fn dim(color: Color32, enabled: bool) -> Color32 {
    if enabled {
        color
    } else {
        color.gamma_multiply(OPACITY_DISABLED)
    }
}

/// Width of `text` laid out on one line, as a label in `ui` shows it.
#[must_use]
pub fn text_width(ui: &Ui, text: impl Into<WidgetText>) -> f32 {
    text.into()
        .into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            FontSelection::Default,
        )
        .size()
        .x
}

/// Paints the focus ring around `rect`.
pub fn focus_ring(painter: &egui::Painter, rect: Rect, corner: u8) {
    let p = Palette::for_dark_mode(painter.ctx().theme() == egui::Theme::Dark);
    let outline = rect.expand(2.0);
    painter.rect_stroke(
        outline.expand(border::EDGE + 3.0),
        CornerRadius::same(corner.saturating_add(7)),
        Stroke::new(6.0, p.signal),
        StrokeKind::Middle,
    );
    painter.rect_stroke(
        outline,
        CornerRadius::same(corner.saturating_add(2)),
        Stroke::new(border::EDGE, p.ink),
        StrokeKind::Outside,
    );
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

/// Visual weight of a button. Use one [`Variant::Primary`] per view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Variant {
    /// The view's main action: signal fill.
    Primary,
    /// A regular action: plate with a control border.
    #[default]
    Secondary,
    /// A quiet action without a body.
    Ghost,
    /// A destructive action, named with its object.
    Danger,
}

/// Control height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ControlSize {
    /// 32 px, for dense tables and toolbars.
    Small,
    /// 40 px, the default.
    #[default]
    Medium,
    /// 48 px, for touch layouts and hero actions.
    Large,
}

impl ControlSize {
    const fn height(self) -> f32 {
        match self {
            Self::Small => size::CONTROL_S,
            Self::Medium => size::CONTROL_M,
            Self::Large => size::CONTROL_L,
        }
    }

    fn font(self) -> FontId {
        match self {
            Self::Small => Type::ControlS.font(),
            _ => Type::Control.font(),
        }
    }

    const fn icon(self) -> f32 {
        match self {
            Self::Small => size::ICON_S,
            _ => size::ICON_M,
        }
    }

    const fn padding(self) -> f32 {
        match self {
            Self::Small => space::S3,
            Self::Medium => space::S4,
            Self::Large => space::S5,
        }
    }
}

/// Body colours of a control: fill, content and border.
fn variant_colors(
    p: &Palette,
    variant: Variant,
    hovered: bool,
    selected: bool,
) -> (Color32, Color32, Stroke) {
    match variant {
        Variant::Primary => (
            if hovered { p.signal_hover } else { p.signal },
            p.on_signal,
            Stroke::new(border::SEAM, p.signal_edge),
        ),
        Variant::Secondary => (
            if hovered || selected { p.well } else { p.plate },
            p.ink,
            Stroke::new(border::SEAM, if hovered { p.ink } else { p.line_strong }),
        ),
        Variant::Ghost => (
            if hovered || selected {
                p.well
            } else {
                Color32::TRANSPARENT
            },
            p.ink,
            Stroke::NONE,
        ),
        Variant::Danger => (
            if hovered {
                p.danger.gamma_multiply(0.85)
            } else {
                p.danger
            },
            p.on_danger,
            Stroke::new(border::SEAM, p.danger_ink),
        ),
    }
}

/// A push button with an optional leading and trailing icon.
#[must_use = "add it with `ui.add(button)`"]
pub struct Button {
    label: String,
    icon: Option<Icon>,
    icon_end: Option<Icon>,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
    min_width: f32,
    fill_width: bool,
}

impl Button {
    /// A secondary button.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            icon_end: None,
            variant: Variant::Secondary,
            size: ControlSize::Medium,
            enabled: true,
            min_width: 0.0,
            fill_width: false,
        }
    }

    /// The view's primary action.
    pub fn primary(label: impl Into<String>) -> Self {
        Self::new(label).variant(Variant::Primary)
    }

    /// A quiet action.
    pub fn ghost(label: impl Into<String>) -> Self {
        Self::new(label).variant(Variant::Ghost)
    }

    /// A destructive action.
    pub fn danger(label: impl Into<String>) -> Self {
        Self::new(label).variant(Variant::Danger)
    }

    /// Sets the variant.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Adds a leading icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a trailing icon.
    pub fn icon_end(mut self, icon: Icon) -> Self {
        self.icon_end = Some(icon);
        self
    }

    /// Sets the height.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Enables or disables the button; state the reason nearby when disabled.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Sets a minimum width.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Stretches the button over the available width.
    pub fn fill_width(mut self, fill: bool) -> Self {
        self.fill_width = fill;
        self
    }

    /// The width the button takes when it is added to `ui`.
    #[must_use]
    pub fn width(&self, ui: &Ui) -> f32 {
        let (_, content) = self.layout(ui);
        self.outer_width(ui, content)
    }

    /// Lays out the label and returns it with the width of the content: the label, its icons and the gaps between them.
    fn layout(&self, ui: &Ui) -> (Arc<Galley>, f32) {
        let galley =
            ui.painter()
                .layout_no_wrap(self.label.clone(), self.size.font(), Color32::PLACEHOLDER);
        let icon_width = |icon: Option<Icon>| icon.map_or(0.0, |_| self.size.icon() + space::S2);
        let content = icon_width(self.icon) + galley.size().x + icon_width(self.icon_end);
        (galley, content)
    }

    /// Width of the button around content `content` points wide.
    fn outer_width(&self, ui: &Ui, content: f32) -> f32 {
        let width = (content + self.size.padding() * 2.0).max(self.min_width);
        if self.fill_width {
            width.max(ui.available_width())
        } else {
            width
        }
    }
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        let (galley, content) = self.layout(ui);
        let width = self.outer_width(ui, content);
        let icon_size = self.size.icon();
        let gap = space::S2;
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, self.size.height()), sense);
        if self.enabled {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        if ui.is_rect_visible(rect) {
            let hovered = self.enabled && response.hovered();
            let pressed = self.enabled && response.is_pointer_button_down_on();
            let (fill, fg, stroke) = variant_colors(p, self.variant, hovered || pressed, false);
            let body = if pressed {
                rect.translate(vec2(0.0, 1.0))
            } else {
                rect
            };
            let painter = ui.painter();
            painter.rect(
                body,
                CornerRadius::same(radius::PART),
                dim(fill, self.enabled),
                Stroke::new(stroke.width, dim(stroke.color, self.enabled)),
                StrokeKind::Inside,
            );
            let fg = dim(fg, self.enabled);
            let mut x = body.center().x - content / 2.0;
            if let Some(icon) = self.icon {
                let r = Rect::from_center_size(
                    pos2(x + icon_size / 2.0, body.center().y),
                    Vec2::splat(icon_size),
                );
                icons::paint(painter, r, icon, fg);
                x += icon_size + gap;
            }
            let text_pos = pos2(x, body.center().y - galley.size().y / 2.0);
            let text_width = galley.size().x;
            painter.galley(text_pos, galley, fg);
            x += text_width + gap;
            if let Some(icon) = self.icon_end {
                let r = Rect::from_center_size(
                    pos2(x + icon_size / 2.0, body.center().y),
                    Vec2::splat(icon_size),
                );
                icons::paint(painter, r, icon, fg);
            }
            if response.has_focus() {
                focus_ring(painter, rect, radius::PART);
            }
        }
        let label = self.label;
        let enabled = self.enabled;
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));
        response
    }
}

/// A square button that shows only an icon. The label becomes its tooltip and accessible name.
#[must_use = "add it with `ui.add(button)`"]
pub struct IconButton {
    icon: Icon,
    label: String,
    variant: Variant,
    size: ControlSize,
    enabled: bool,
    selected: bool,
}

impl IconButton {
    /// A ghost icon button.
    pub fn new(icon: Icon, label: impl Into<String>) -> Self {
        Self {
            icon,
            label: label.into(),
            variant: Variant::Ghost,
            size: ControlSize::Medium,
            enabled: true,
            selected: false,
        }
    }

    /// Sets the variant.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// Sets the size.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Enables or disables the button.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Marks the button as switched on, e.g. a favourite.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

impl Widget for IconButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        let side = self.size.height();
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), sense);
        let response = if self.enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        if ui.is_rect_visible(rect) {
            let hovered = self.enabled && response.hovered();
            let pressed = self.enabled && response.is_pointer_button_down_on();
            let (mut fill, mut fg, stroke) =
                variant_colors(p, self.variant, hovered || pressed, false);
            if self.selected {
                fill = if hovered { p.signal_hover } else { p.signal };
                fg = p.on_signal;
            }
            let body = if pressed {
                rect.translate(vec2(0.0, 1.0))
            } else {
                rect
            };
            let stroke = if self.selected {
                Stroke::new(border::SEAM, p.signal_edge)
            } else {
                stroke
            };
            ui.painter().rect(
                body,
                CornerRadius::same(radius::PART),
                dim(fill, self.enabled),
                Stroke::new(stroke.width, dim(stroke.color, self.enabled)),
                StrokeKind::Inside,
            );
            let icon_rect = Rect::from_center_size(body.center(), Vec2::splat(self.size.icon()));
            icons::paint(ui.painter(), icon_rect, self.icon, dim(fg, self.enabled));
            if response.has_focus() {
                focus_ring(ui.painter(), rect, radius::PART);
            }
        }
        let label = self.label;
        let (enabled, selected) = (self.enabled, self.selected);
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, &label));
        response.on_hover_text(label)
    }
}

// ---------------------------------------------------------------------------
// Printed labels
// ---------------------------------------------------------------------------

/// Horizontal padding inside a [`badge`] on each side.
const BADGE_PADDING: f32 = 6.0;

/// Lays out the text of a [`badge`].
fn badge_galley(ui: &Ui, text: &str) -> Arc<Galley> {
    ui.painter().layout_no_wrap(
        text.to_uppercase(),
        Type::Label.font(),
        Color32::PLACEHOLDER,
    )
}

/// The width a [`badge`] with `text` takes.
#[must_use]
pub fn badge_width(ui: &Ui, text: &str) -> f32 {
    badge_galley(ui, text).size().x + 2.0 * BADGE_PADDING
}

/// A printed label: one to three uppercase words in Mono on a solid block, e.g. a state, a count or an ID.
pub fn badge(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let p = Palette::of(ui);
    let (fill, fg) = match tone {
        Tone::Neutral => (p.well, p.ink_2),
        other => p.tone(other),
    };
    let galley = badge_galley(ui, text);
    let size = vec2(galley.size().x + 2.0 * BADGE_PADDING, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::LABEL), fill);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, fg);
    }
    response
}

/// Icon whose outline encodes a status: circle, triangle, octagon or square.
#[must_use]
pub const fn status_icon(tone: Tone) -> Icon {
    match tone {
        Tone::Success => Icon::Success,
        Tone::Warning => Icon::Warning,
        Tone::Danger => Icon::Danger,
        Tone::Info => Icon::Info,
        _ => Icon::Minus,
    }
}

/// A status: a shaped icon and a word, both in the status ink.
pub fn status(ui: &mut Ui, tone: Tone, text: &str) -> Response {
    let p = Palette::of(ui);
    let color = p.tone_ink(tone);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S1 + 2.0;
        icons::show(ui, status_icon(tone), size::ICON_S, color);
        ui.label(Type::Label.rich(text).color(color));
    })
    .response
}

/// Paints a label strip: the body's name on the left and one fact about it on the right.
pub fn paint_strip(
    painter: &egui::Painter,
    rect: Rect,
    left: &str,
    right: Option<&str>,
    tone: Tone,
    corner: CornerRadius,
) {
    let p = Palette::for_dark_mode(painter.ctx().theme() == egui::Theme::Dark);
    let (fill, fg) = match tone {
        Tone::Neutral => (p.well, p.ink_2),
        other => p.tone(other),
    };
    painter.rect_filled(rect, corner, fill);
    let font = Type::Label.font();
    painter.text(
        pos2(rect.left() + space::S3, rect.center().y),
        Align2::LEFT_CENTER,
        left.to_uppercase(),
        font.clone(),
        fg,
    );
    if let Some(right) = right {
        painter.text(
            pos2(rect.right() - space::S3, rect.center().y),
            Align2::RIGHT_CENTER,
            right.to_uppercase(),
            font,
            fg,
        );
    }
}

/// A label strip over the available width.
pub fn label_strip(ui: &mut Ui, left: &str, right: Option<&str>, tone: Tone) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::STRIP), Sense::hover());
    paint_strip(ui.painter(), rect, left, right, tone, CornerRadius::ZERO);
    response
}

// ---------------------------------------------------------------------------
// Bodies
// ---------------------------------------------------------------------------

/// Head of a body: a label strip.
#[derive(Debug, Clone, Copy)]
pub struct Strip<'a> {
    /// Name of the body.
    pub left: &'a str,
    /// One fact about it.
    pub right: Option<&'a str>,
    /// Fill of the strip.
    pub tone: Tone,
}

/// A resting body: `plate` with a `line` seam, optionally headed by a label strip.
pub fn body<R>(
    ui: &mut Ui,
    head: Option<Strip<'_>>,
    padding: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.plate)
        .stroke(Stroke::new(border::SEAM, p.line))
        .corner_radius(CornerRadius::same(radius::BODY))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(head) = head {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), size::STRIP), Sense::hover());
                let corner = CornerRadius {
                    nw: radius::BODY,
                    ne: radius::BODY,
                    sw: 0,
                    se: 0,
                };
                paint_strip(
                    ui.painter(),
                    rect.shrink(border::SEAM),
                    head.left,
                    head.right,
                    head.tone,
                    corner,
                );
            }
            // Truncation is intended: margins are whole points.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "padding tokens are small whole numbers"
            )]
            let margin = Margin::same(padding as i8);
            Frame::new()
                .inner_margin(margin)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(space::S2, space::S2);
                    add_contents(ui)
                })
                .inner
        })
}

/// Frame of a floating body: `plate_raised` with an ink edge.
pub fn raised_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.plate_raised)
        .stroke(Stroke::new(border::SEAM, p.ink))
        .corner_radius(CornerRadius::same(radius::BODY))
        .inner_margin(Margin::same(24))
}

// ---------------------------------------------------------------------------
// Toggles
// ---------------------------------------------------------------------------

/// Size of a [`switch`].
const SWITCH_SIZE: Vec2 = vec2(40.0, 22.0);

/// A switch for an immediate on/off setting.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = Palette::of(ui);
    let (rect, mut response) = ui.allocate_exact_size(SWITCH_SIZE, Sense::click());
    response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let painter = ui.painter();
        let pill = CornerRadius::same(radius::PILL);
        if *on {
            let fill = if response.hovered() {
                p.signal_hover
            } else {
                p.signal
            };
            painter.rect(
                rect,
                pill,
                fill,
                Stroke::new(border::SEAM, p.signal_edge),
                StrokeKind::Inside,
            );
        } else {
            let fill = if response.hovered() { p.well } else { p.plate };
            painter.rect(
                rect,
                pill,
                fill,
                Stroke::new(border::SEAM, p.line_strong),
                StrokeKind::Inside,
            );
        }
        let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
        let knob = if *on { p.on_signal } else { p.ink };
        painter.circle_filled(pos2(knob_x, rect.center().y), 7.0, knob);
        if response.has_focus() {
            focus_ring(painter, rect, radius::PILL);
        }
    }
    let state = *on;
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, state, ""));
    response
}

/// A setting row: a label with optional help text on the left and a switch on the right.
pub fn switch_row(ui: &mut Ui, on: &mut bool, label: &str, help: Option<&str>) -> Response {
    let p = Palette::of(ui);
    ui.horizontal(|ui| {
        // The text wraps before the switch instead of running under it.
        let text_width = (ui.available_width() - SWITCH_SIZE.x - space::S4).max(0.0);
        ui.vertical(|ui| {
            ui.set_max_width(text_width);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(Type::Control.rich(label).color(p.ink));
            if let Some(help) = help {
                ui.label(Type::BodyS.rich(help).color(p.ink_2));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| switch(ui, on))
            .inner
    })
    .inner
}

/// A checkbox with a label.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: &str) -> Response {
    let p = Palette::of(ui);
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), Type::BodyS.font(), Color32::PLACEHOLDER);
    let box_size = 18.0;
    let size = vec2(
        box_size + space::S2 + galley.size().x,
        box_size.max(galley.size().y),
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let square = Rect::from_min_size(
            pos2(rect.left(), rect.center().y - box_size / 2.0),
            Vec2::splat(box_size),
        );
        let corner = CornerRadius::same(radius::PART);
        if *checked {
            let fill = if response.hovered() {
                p.signal_hover
            } else {
                p.signal
            };
            painter.rect(
                square,
                corner,
                fill,
                Stroke::new(border::SEAM, p.signal_edge),
                StrokeKind::Inside,
            );
            icons::paint(painter, square.shrink(2.0), Icon::Check, p.on_signal);
        } else {
            let (fill, edge) = if response.hovered() {
                (p.well, p.ink)
            } else {
                (p.plate, p.line_strong)
            };
            painter.rect(
                square,
                corner,
                fill,
                Stroke::new(border::SEAM, edge),
                StrokeKind::Inside,
            );
        }
        let text_pos = pos2(
            square.right() + space::S2,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(text_pos, galley, p.ink);
        if response.has_focus() {
            focus_ring(painter, square, radius::PART);
        }
    }
    let state = *checked;
    let label = text.to_owned();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, state, &label));
    response
}

/// A segmented control: mutually exclusive options as a row of separate buttons; the selected one uses the signal fill.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> Response {
    let p = Palette::of(ui);
    let height = size::CONTROL_S;
    let inner = ui.horizontal(|ui| {
        // The same gap as between the chips of a wrapped row, so every bordered option reads as its own button.
        ui.spacing_mut().item_spacing.x = space::S1 + 2.0;
        let mut changed = false;
        for (option, label) in options {
            let selected = *value == *option;
            let font = if selected {
                FontId::new(13.0, FontFamily::Name(TEXT_SEMIBOLD.into()))
            } else {
                FontId::new(13.0, FontFamily::Proportional)
            };
            let galley =
                ui.painter()
                    .layout_no_wrap((*label).to_owned(), font, Color32::PLACEHOLDER);
            let (rect, response) =
                ui.allocate_exact_size(vec2(galley.size().x + space::S6, height), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() && !selected {
                *value = *option;
                changed = true;
            }
            let painter = ui.painter();
            let corner = CornerRadius::same(radius::PART);
            if selected {
                painter.rect(
                    rect,
                    corner,
                    p.signal,
                    Stroke::new(border::SEAM, p.signal_edge),
                    StrokeKind::Inside,
                );
            } else {
                let fill = if response.hovered() { p.well } else { p.plate };
                painter.rect(
                    rect,
                    corner,
                    fill,
                    Stroke::new(border::SEAM, p.line_strong),
                    StrokeKind::Inside,
                );
            }
            let fg = if selected { p.on_signal } else { p.ink };
            painter.galley(rect.center() - galley.size() / 2.0, galley, fg);
            if response.has_focus() {
                focus_ring(painter, rect, radius::PART);
            }
            let label = (*label).to_owned();
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, &label));
        }
        changed
    });
    let mut response = inner.response;
    if inner.inner {
        response.mark_changed();
    }
    response
}

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

/// A sidebar entry with an icon, a label and an optional count.
pub fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    count: Option<usize>,
) -> Response {
    let p = Palette::of(ui);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::CONTROL_M), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let corner = CornerRadius::same(radius::PART);
        let fg = if selected {
            painter.rect(
                rect,
                corner,
                p.signal,
                Stroke::new(border::SEAM, p.signal_edge),
                StrokeKind::Inside,
            );
            p.on_signal
        } else {
            if response.hovered() {
                painter.rect_filled(rect, corner, p.well);
            }
            p.ink
        };
        let icon_rect = Rect::from_center_size(
            pos2(
                rect.left() + space::S3 + size::ICON_M / 2.0,
                rect.center().y,
            ),
            Vec2::splat(size::ICON_M),
        );
        icons::paint(painter, icon_rect, icon, fg);
        let font = if selected {
            FontId::new(15.0, FontFamily::Name(TEXT_SEMIBOLD.into()))
        } else {
            FontId::new(15.0, FontFamily::Proportional)
        };
        painter.text(
            pos2(icon_rect.right() + space::S3, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
        if let Some(count) = count.filter(|c| *c > 0) {
            let (fill, text) = if selected {
                (p.on_signal, p.signal)
            } else {
                (p.inverse, p.on_inverse)
            };
            let galley = painter.layout_no_wrap(count.to_string(), Type::Label.font(), text);
            let badge = Rect::from_min_size(
                pos2(
                    rect.right() - space::S3 - galley.size().x - 10.0,
                    rect.center().y - 10.0,
                ),
                vec2(galley.size().x + 10.0, 20.0),
            );
            painter.rect_filled(badge, CornerRadius::same(radius::LABEL), fill);
            painter.galley(badge.center() - galley.size() / 2.0, galley, text);
        }
        if response.has_focus() {
            focus_ring(painter, rect, radius::PART);
        }
    }
    let label = label.to_owned();
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, &label));
    response
}

// ---------------------------------------------------------------------------
// Progress
// ---------------------------------------------------------------------------

/// A progress track; `None` shows an indeterminate sweep.
pub fn progress_bar(ui: &mut Ui, fraction: Option<f32>) -> Response {
    let p = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let corner = CornerRadius::same(radius::LABEL);
        painter.rect_filled(rect, corner, p.well);
        let fill_rect = match fraction {
            Some(f) => Rect::from_min_max(
                rect.min,
                pos2(
                    egui::lerp(rect.left()..=rect.right(), f.clamp(0.0, 1.0)),
                    rect.bottom(),
                ),
            ),
            None => {
                let time = ui.input(|i| i.time);
                // f64 -> f32 is precise enough for an animation phase in 0..1.
                #[expect(clippy::cast_possible_truncation, reason = "animation phase")]
                let phase = (time * 0.8).fract() as f32;
                let width = rect.width() * 0.3;
                let start = rect.left() - width + (rect.width() + width) * phase;
                ui.ctx().request_repaint();
                Rect::from_x_y_ranges(
                    start.max(rect.left())..=(start + width).min(rect.right()),
                    rect.y_range(),
                )
            }
        };
        if fill_rect.width() > 0.0 {
            painter.rect(
                fill_rect,
                corner,
                p.signal,
                Stroke::new(border::SEAM, p.signal_edge),
                StrokeKind::Inside,
            );
        }
    }
    response
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/// A single-line text input on `plate` with a control border.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let p = Palette::of(ui);
    let response = ui.add(
        TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(p.ink_3))
            .font(FontId::new(15.0, FontFamily::Proportional))
            .text_color(p.ink)
            .margin(Margin::symmetric(12, 9))
            .desired_width(f32::INFINITY),
    );
    if response.has_focus() {
        focus_ring(ui.painter(), response.rect, radius::PART);
    }
    response
}

/// A labelled form field: the label above, the control, then help or an error message under it.
pub fn field<R>(
    ui: &mut Ui,
    label: &str,
    help: Option<&str>,
    error: Option<&str>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = Palette::of(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = space::S1 + 2.0;
        ui.label(Type::ControlS.rich(label).color(p.ink));
        let inner = add_contents(ui);
        if let Some(error) = error {
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Danger, size::ICON_S, p.danger_ink);
                ui.label(Type::BodyS.rich(error).color(p.danger_ink));
            });
        } else if let Some(help) = help {
            ui.label(Type::Caption.rich(help).color(p.ink_2));
        }
        inner
    })
    .inner
}

/// A page title with a one-line description.
pub fn page_header(ui: &mut Ui, title: &str, description: &str) {
    let p = Palette::of(ui);
    ui.label(Type::DisplayL.rich(title).color(p.ink));
    ui.add_space(space::S2);
    ui.label(Type::BodyS.rich(description).color(p.ink_2));
}

/// A page title with actions at the end of its line and the description under both, across the full width.
///
/// `add_actions` draws the actions right to left, centred on the title, and gets the width they can take without coming closer than [`space::S4`] to the title, so it can shorten them in a narrow window.
pub fn page_header_with_actions<R>(
    ui: &mut Ui,
    title: &str,
    description: &str,
    add_actions: impl FnOnce(&mut Ui, f32) -> R,
) -> R {
    let p = Palette::of(ui);
    let inner = ui
        .horizontal(|ui| {
            ui.label(Type::DisplayL.rich(title).color(p.ink));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let room = ui.available_width() - space::S4;
                add_actions(ui, room)
            })
            .inner
        })
        .inner;
    ui.add_space(space::S2);
    ui.label(Type::BodyS.rich(description).color(p.ink_2));
    inner
}

/// A centred empty state: what will appear here and room for the first action.
pub fn empty_state(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    text: &str,
    add_action: impl FnOnce(&mut Ui),
) {
    let p = Palette::of(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(space::S12);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::BODY), p.well);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(size::ICON_L)),
            icon,
            p.ink_3,
        );
        corner_marks(ui.painter(), rect.expand(10.0), p.line);
        ui.add_space(space::S4);
        ui.label(Type::HeadingS.rich(title).color(p.ink));
        ui.add_space(space::S1);
        ui.label(Type::BodyS.rich(text).color(p.ink_2));
        ui.add_space(space::S4);
        add_action(ui);
        ui.add_space(space::S12);
    });
}

/// A page-level message on a status fill with a shaped icon, and an optional action. Returns the action's response.
pub fn banner(ui: &mut Ui, tone: Tone, text: &str, action: Option<&str>) -> Option<Response> {
    let p = Palette::of(ui);
    let (fill, fg) = p.tone(tone);
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(radius::PART))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::show(ui, status_icon(tone), size::ICON_M, fg);
                ui.label(Type::BodyS.rich(text).color(fg));
                action.map(|label| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let galley_text = Type::ControlS.rich(label).color(fg);
                        ui.add(
                            egui::Button::new(galley_text)
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(border::SEAM, fg)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                    })
                    .inner
                })
            })
            .inner
        })
        .inner
}

/// A stat: a printed label and a figure.
pub fn stat(ui: &mut Ui, label: &str, value: &str) {
    let p = Palette::of(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = space::S1;
        ui.label(Type::Label.rich(label).color(p.ink_3));
        ui.label(Type::Figure.rich(value).color(p.ink));
    });
}

// ---------------------------------------------------------------------------
// Graphic layer
// ---------------------------------------------------------------------------

/// Crop marks at the corners of `rect`. Decoration only: never carries information.
pub fn corner_marks(painter: &egui::Painter, rect: Rect, color: Color32) {
    let arm = 8.0;
    let stroke = Stroke::new(border::SEAM, color);
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.left_bottom(), 1.0, -1.0),
        (rect.right_bottom(), -1.0, -1.0),
    ] {
        painter.line_segment([corner, corner + vec2(arm * dx, 0.0)], stroke);
        painter.line_segment([corner, corner + vec2(0.0, arm * dy)], stroke);
    }
}

/// A tick ruler along the bottom edge of `rect`, every 8 points with a long tick every 40.
pub fn tick_ruler(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(border::SEAM, color);
    let mut x = rect.left();
    let mut index = 0_u32;
    while x <= rect.right() {
        let length = if index.is_multiple_of(5) { 8.0 } else { 4.0 };
        painter.line_segment(
            [pos2(x, rect.bottom()), pos2(x, rect.bottom() - length)],
            stroke,
        );
        x += 8.0;
        index += 1;
    }
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

/// Outcome of a confirmation dialog in the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogResult {
    /// Still open.
    Open,
    /// The user confirmed.
    Confirmed,
    /// The user cancelled, pressed Escape or clicked outside.
    Cancelled,
}

/// Texts of a confirmation dialog.
#[derive(Debug, Clone, Copy)]
pub struct Confirm<'a> {
    /// Title, set as a card title.
    pub title: &'a str,
    /// What will happen.
    pub body: &'a str,
    /// Verb that names the result, e.g. "Delete build".
    pub confirm: &'a str,
    /// Label of the cancel button.
    pub cancel: &'a str,
    /// Whether the action is destructive.
    pub danger: bool,
}

/// Shows a blocking confirmation dialog over a scrim.
pub fn confirm_dialog(ctx: &egui::Context, id: Id, texts: Confirm<'_>) -> DialogResult {
    let p = Palette::of_ctx(ctx);
    let modal = egui::Modal::new(id)
        .frame(raised_frame(p))
        .backdrop_color(p.scrim)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(Type::DisplayS.rich(texts.title).color(p.ink));
            ui.add_space(space::S3);
            ui.label(Type::BodyS.rich(texts.body).color(p.ink_2));
            ui.add_space(space::S6);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirm = if texts.danger {
                    Button::danger(texts.confirm).icon(Icon::Trash)
                } else {
                    Button::primary(texts.confirm)
                };
                if ui.add(confirm).clicked() {
                    return DialogResult::Confirmed;
                }
                if ui.add(Button::ghost(texts.cancel)).clicked() {
                    return DialogResult::Cancelled;
                }
                DialogResult::Open
            })
            .inner
        });
    match modal.inner {
        DialogResult::Open if modal.should_close() => DialogResult::Cancelled,
        other => other,
    }
}

/// A transient message about the outcome of an action.
#[derive(Debug, Clone)]
struct Toast {
    id: u64,
    tone: Tone,
    text: String,
    expires_at: f64,
}

/// Queue of toasts shown in the bottom-right corner on the inverse fill.
#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<Toast>,
    next_id: u64,
}

impl Toasts {
    /// Number of toasts waiting or on screen.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether no toast is waiting or on screen.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Adds a toast. Errors stay longer than other messages.
    pub fn push(&mut self, ctx: &egui::Context, tone: Tone, text: impl Into<String>) {
        let seconds = if tone == Tone::Danger { 10.0 } else { 5.0 };
        let now = ctx.input(|i| i.time);
        self.next_id += 1;
        self.items.push(Toast {
            id: self.next_id,
            tone,
            text: text.into(),
            expires_at: now + seconds,
        });
        // Keep the stack short: drop the oldest beyond four.
        if self.items.len() > 4 {
            self.items.remove(0);
        }
        ctx.request_repaint();
    }

    /// Draws the toasts and drops expired ones.
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.items.retain(|t| t.expires_at > now);
        if self.items.is_empty() {
            return;
        }
        let p = Palette::of_ctx(ctx);
        let mut dismissed = None;
        egui::Area::new(Id::unique("datum-toasts"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-space::S6, -space::S6))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = space::S2;
                for toast in &self.items {
                    Frame::new()
                        .fill(p.inverse)
                        .corner_radius(CornerRadius::same(radius::PART))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.horizontal(|ui| {
                                let (fill, on) = match toast.tone {
                                    Tone::Neutral | Tone::Inverse => (p.on_inverse, p.inverse),
                                    other => p.tone(other),
                                };
                                let (tile, _) =
                                    ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                                ui.painter().rect_filled(
                                    tile,
                                    CornerRadius::same(radius::LABEL),
                                    fill,
                                );
                                icons::paint(
                                    ui.painter(),
                                    tile.shrink(3.0),
                                    status_icon(toast.tone),
                                    on,
                                );
                                ui.add(
                                    egui::Label::new(
                                        Type::BodyS.rich(&toast.text).color(p.on_inverse),
                                    )
                                    .wrap(),
                                );
                                let close = ui
                                    .add(
                                        egui::Button::new(
                                            Type::ControlS.rich("×").color(p.on_inverse),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if close.clicked() {
                                    dismissed = Some(toast.id);
                                }
                            });
                        });
                }
            });
        if let Some(id) = dismissed {
            self.items.retain(|t| t.id != id);
        }
        if let Some(next) = self.items.iter().map(|t| t.expires_at).reduce(f64::min) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((next - now).max(0.05)));
        }
    }
}

/// Paints a small inline icon-and-text row in a given colour; returns its response.
pub fn icon_label(ui: &mut Ui, icon: Icon, text: RichText, color: Color32) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S1 + 2.0;
        icons::show(ui, icon, size::ICON_S, color);
        ui.label(text.color(color));
    })
    .response
}

/// Point inside `rect` at the given fractions of its size.
#[must_use]
pub fn rect_point(rect: Rect, fx: f32, fy: f32) -> Pos2 {
    pos2(
        egui::lerp(rect.left()..=rect.right(), fx),
        egui::lerp(rect.top()..=rect.bottom(), fy),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_take_the_width_they_report() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        let mut widths = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths.clear();
            for button in [
                Button::new("Launch"),
                Button::new("Launch").icon(Icon::Play),
                Button::ghost("Install update")
                    .icon(Icon::Download)
                    .icon_end(Icon::ChevronDown)
                    .size(ControlSize::Small),
                Button::primary("OK").min_width(120.0),
                Button::new("Wide").fill_width(true),
            ] {
                let reported = button.width(ui);
                widths.push((reported, ui.add(button).rect.width()));
            }
        });
        // There is no renderer to upload the font atlas to.
        output.textures_delta.clear();
        assert_eq!(widths.len(), 5);
        for (reported, taken) in widths {
            assert!(
                (reported - taken).abs() < 0.01,
                "reported {reported}, took {taken}"
            );
        }
    }

    #[test]
    fn labels_and_badges_take_the_width_they_report() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        let mut widths = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths.clear();
            ui.horizontal(|ui| {
                for text in [
                    Type::Label.rich("windows-x64"),
                    Type::Data.rich("4.2.12"),
                    Type::DisplayL.rich("Библиотека"),
                ] {
                    let reported = text_width(ui, text.clone());
                    widths.push((reported, ui.label(text).rect.width()));
                }
                for text in ["LTS", "Запущено: 2"] {
                    let reported = badge_width(ui, text);
                    widths.push((reported, badge(ui, text, Tone::Info).rect.width()));
                }
            });
        });
        // There is no renderer to upload the font atlas to.
        output.textures_delta.clear();
        assert_eq!(widths.len(), 5);
        for (reported, taken) in widths {
            assert!(
                (reported - taken).abs() < 0.01,
                "reported {reported}, took {taken}"
            );
        }
    }
}
