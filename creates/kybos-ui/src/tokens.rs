//! DATUM design tokens.
//!
//! Neutrals carry about nine tenths of a screen. `signal` is a fill only, never text or lines, and every signal fill carries `on_signal` content and a `signal_edge` keyline. Status colours are reserved for state and always come with a shaped icon and a word.

use egui::Color32;

/// A livery colour: a solid identity block and the colour of content on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Livery {
    /// The block fill.
    pub fill: Color32,
    /// Text and icons on the block.
    pub on: Color32,
}

/// Every colour token of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Page ground.
    pub canvas: Color32,
    /// Resting bodies: cards, panels, inputs, table rows.
    pub plate: Color32,
    /// Floating bodies: menus, popovers, dialogs; always with an ink edge.
    pub plate_raised: Color32,
    /// Recessed areas and the hover fill of a plate.
    pub well: Color32,
    /// Primary text, strong edges and the focus outline.
    pub ink: Color32,
    /// Secondary text.
    pub ink_2: Color32,
    /// Tertiary text, placeholders and decals.
    pub ink_3: Color32,
    /// Decorative seams and resting-body borders.
    pub line: Color32,
    /// Control borders.
    pub line_strong: Color32,
    /// Inverse fill: tooltips, toasts, emphasis strips.
    pub inverse: Color32,
    /// Content on inverse.
    pub on_inverse: Color32,
    /// The fluorescent fill: primary action, selection, progress, focus halo.
    pub signal: Color32,
    /// Content on signal.
    pub on_signal: Color32,
    /// Keyline around a signal fill.
    pub signal_edge: Color32,
    /// Hover and pressed step of signal.
    pub signal_hover: Color32,
    /// Quiet selection.
    pub signal_soft: Color32,
    /// Success fill.
    pub success: Color32,
    /// Content on success.
    pub on_success: Color32,
    /// Success as text, icon or border.
    pub success_ink: Color32,
    /// Warning fill.
    pub warning: Color32,
    /// Content on warning.
    pub on_warning: Color32,
    /// Warning as text, icon or border.
    pub warning_ink: Color32,
    /// Danger fill.
    pub danger: Color32,
    /// Content on danger.
    pub on_danger: Color32,
    /// Danger as text, icon or border.
    pub danger_ink: Color32,
    /// Info fill.
    pub info: Color32,
    /// Content on info.
    pub on_info: Color32,
    /// Info as text, icon or border.
    pub info_ink: Color32,
    /// Identity colours in their fixed order: cobalt, coral, teal, amber, magenta, green, violet.
    pub livery: [Livery; 7],
    /// Veil under dialogs.
    pub scrim: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    // Truncation to u8 is intended: each shift isolates one colour channel.
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn livery(fill: u32, on: u32) -> Livery {
    Livery {
        fill: rgb(fill),
        on: rgb(on),
    }
}

/// The light theme.
pub const LIGHT: Palette = Palette {
    canvas: rgb(0xe8eae5),
    plate: rgb(0xf8f9f6),
    plate_raised: rgb(0xffffff),
    well: rgb(0xdcdfd8),
    ink: rgb(0x000000),
    ink_2: rgb(0x3a3f3b),
    ink_3: rgb(0x5c635e),
    line: rgb(0xc6cac3),
    line_strong: rgb(0x767d77),
    inverse: rgb(0x000000),
    on_inverse: rgb(0xf2f4ef),
    signal: rgb(0xc5f52b),
    on_signal: rgb(0x000000),
    signal_edge: rgb(0x000000),
    signal_hover: rgb(0xb2e010),
    signal_soft: rgb(0xdff0a0),
    success: rgb(0x19c37d),
    on_success: rgb(0x000000),
    success_ink: rgb(0x0a6b3d),
    warning: rgb(0xffb020),
    on_warning: rgb(0x000000),
    warning_ink: rgb(0x7d5200),
    danger: rgb(0xff4433),
    on_danger: rgb(0x000000),
    danger_ink: rgb(0xb3200c),
    info: rgb(0x2447f5),
    on_info: rgb(0xffffff),
    info_ink: rgb(0x1f3fd6),
    livery: [
        livery(0x2447f5, 0xffffff),
        livery(0xf2602e, 0x000000),
        livery(0x009c87, 0x000000),
        livery(0xf2a600, 0x000000),
        livery(0xe23d8c, 0x000000),
        livery(0x2e9e3f, 0x000000),
        livery(0x7b5ce6, 0xffffff),
    ],
    scrim: Color32::from_rgba_premultiplied(0, 0, 0, 153),
};

/// The dark theme. It has its own value for every token; it is not an inversion.
pub const DARK: Palette = Palette {
    canvas: rgb(0x000000),
    plate: rgb(0x141614),
    plate_raised: rgb(0x1f221f),
    well: rgb(0x0a0b0a),
    ink: rgb(0xf2f4ef),
    ink_2: rgb(0xb7bcb5),
    ink_3: rgb(0x8b928c),
    line: rgb(0x2b2f2b),
    line_strong: rgb(0x6c736d),
    inverse: rgb(0xf2f4ef),
    on_inverse: rgb(0x000000),
    signal: rgb(0xc5f52b),
    on_signal: rgb(0x000000),
    signal_edge: rgb(0xc5f52b),
    signal_hover: rgb(0xd6ff57),
    signal_soft: rgb(0x2a3312),
    success: rgb(0x19c37d),
    on_success: rgb(0x000000),
    success_ink: rgb(0x4fd69a),
    warning: rgb(0xffb020),
    on_warning: rgb(0x000000),
    warning_ink: rgb(0xffc04d),
    danger: rgb(0xff4433),
    on_danger: rgb(0x000000),
    danger_ink: rgb(0xff7a62),
    info: rgb(0x5b7cff),
    on_info: rgb(0x000000),
    info_ink: rgb(0x8ea2ff),
    livery: [
        livery(0x5b7cff, 0x000000),
        livery(0xf26a3a, 0x000000),
        livery(0x0fae97, 0x000000),
        livery(0xcc8f12, 0x000000),
        livery(0xf0559d, 0x000000),
        livery(0x36b24a, 0x000000),
        livery(0x9a82f5, 0x000000),
    ],
    scrim: Color32::from_rgba_premultiplied(0, 0, 0, 199),
};

impl Palette {
    /// The palette of the given mode.
    #[must_use]
    pub const fn for_dark_mode(dark: bool) -> &'static Self {
        if dark { &DARK } else { &LIGHT }
    }

    /// The palette matching the visuals of `ui`.
    #[must_use]
    pub fn of(ui: &egui::Ui) -> &'static Self {
        Self::for_dark_mode(ui.visuals().dark_mode)
    }

    /// The palette matching the active theme of `ctx`.
    #[must_use]
    pub fn of_ctx(ctx: &egui::Context) -> &'static Self {
        Self::for_dark_mode(ctx.theme() == egui::Theme::Dark)
    }

    /// Fill and content colours of a tone.
    #[must_use]
    pub fn tone(&self, tone: Tone) -> (Color32, Color32) {
        match tone {
            Tone::Neutral => (self.well, self.ink),
            Tone::Inverse => (self.inverse, self.on_inverse),
            Tone::Signal => (self.signal, self.on_signal),
            Tone::Success => (self.success, self.on_success),
            Tone::Warning => (self.warning, self.on_warning),
            Tone::Danger => (self.danger, self.on_danger),
            Tone::Info => (self.info, self.on_info),
            Tone::Livery(index) => {
                let livery = self.livery[usize::from(index) % self.livery.len()];
                (livery.fill, livery.on)
            }
        }
    }

    /// Colour of a status used as text, icon or border on neutral surfaces.
    #[must_use]
    pub const fn tone_ink(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Success => self.success_ink,
            Tone::Warning => self.warning_ink,
            Tone::Danger => self.danger_ink,
            Tone::Info => self.info_ink,
            _ => self.ink_2,
        }
    }
}

/// Semantic colour role of a badge, strip, banner or toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Default label strip on `well`.
    Neutral,
    /// Emphasis on `inverse`.
    Inverse,
    /// The signal fill, for the current selection.
    Signal,
    /// Success state.
    Success,
    /// Warning state.
    Warning,
    /// Danger or error state.
    Danger,
    /// Informational state.
    Info,
    /// Identity colour by index in the fixed livery order.
    Livery(u8),
}

/// Spacing scale on a 4 px unit.
pub mod space {
    /// Hairline gaps.
    pub const S1: f32 = 4.0;
    /// Gaps inside a control; between related items.
    pub const S2: f32 = 8.0;
    /// Control padding; gaps in dense lists.
    pub const S3: f32 = 12.0;
    /// Compact body padding.
    pub const S4: f32 = 16.0;
    /// Gaps between form fields.
    pub const S5: f32 = 20.0;
    /// Default body padding; gaps between bodies.
    pub const S6: f32 = 24.0;
    /// Roomy body padding.
    pub const S8: f32 = 32.0;
    /// Gaps between groups inside a page.
    pub const S10: f32 = 40.0;
    /// Gaps between sections.
    pub const S12: f32 = 48.0;
    /// Gaps between major sections; empty-state padding.
    pub const S16: f32 = 64.0;
}

/// Corner radii chosen by role.
pub mod radius {
    /// Printed things: badges, tags, label strips.
    pub const LABEL: u8 = 0;
    /// Parts: buttons, inputs, checkboxes.
    pub const PART: u8 = 4;
    /// Bodies: cards, panels, dialogs.
    pub const BODY: u8 = 10;
    /// Shells: trays and hero panels.
    pub const SHELL: u8 = 20;
    /// State only: switches and status marks.
    pub const PILL: u8 = u8::MAX;
}

/// Fixed sizes.
pub mod size {
    /// Small control height.
    pub const CONTROL_S: f32 = 32.0;
    /// Default control height.
    pub const CONTROL_M: f32 = 40.0;
    /// Large control height.
    pub const CONTROL_L: f32 = 48.0;
    /// Icons inside small controls.
    pub const ICON_S: f32 = 16.0;
    /// Default icon size.
    pub const ICON_M: f32 = 20.0;
    /// Icons in navigation and empty states.
    pub const ICON_L: f32 = 24.0;
    /// Label strip height.
    pub const STRIP: f32 = 28.0;
    /// Top bar height.
    pub const TOPBAR: f32 = 56.0;
    /// Sidebar width.
    pub const SIDEBAR: f32 = 248.0;
}

/// Border widths.
pub mod border {
    /// Seams and control borders.
    pub const SEAM: f32 = 1.0;
    /// Focus outline, invalid fields, selected markers.
    pub const EDGE: f32 = 2.0;
    /// Tray frame around a key body.
    pub const TRAY: f32 = 6.0;
}

/// Opacity of disabled controls.
pub const OPACITY_DISABLED: f32 = 0.45;

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: Color32) -> f32 {
        let channel = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_meets_contrast_floor_in_both_themes() {
        for p in [&LIGHT, &DARK] {
            for ground in [p.canvas, p.plate, p.plate_raised, p.well] {
                assert!(contrast(p.ink, ground) >= 4.5);
                assert!(contrast(p.ink_2, ground) >= 4.5);
                assert!(contrast(p.ink_3, ground) >= 4.5);
                assert!(contrast(p.line_strong, ground) >= 3.0);
            }
            assert!(contrast(p.on_signal, p.signal) >= 4.5);
            assert!(contrast(p.on_inverse, p.inverse) >= 4.5);
            for tone in [Tone::Success, Tone::Warning, Tone::Danger, Tone::Info] {
                let (fill, on) = p.tone(tone);
                assert!(contrast(on, fill) >= 4.5, "{tone:?}");
            }
        }
    }

    #[test]
    fn rgb_unpacks_channels() {
        assert_eq!(rgb(0x123456), Color32::from_rgb(0x12, 0x34, 0x56));
    }
}
