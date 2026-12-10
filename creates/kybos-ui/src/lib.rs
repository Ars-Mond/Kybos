//! The DATUM design system for egui.
//!
//! DATUM builds interfaces like labelled equipment: neutral bodies, printed labels and one fluorescent signal colour spent on the primary action, the current selection, progress and focus. This crate translates its tokens and components to egui:
//!
//! - [`tokens`]: colours for the light and dark themes, spacing, radii and sizes;
//! - [`fonts`]: the four typefaces (Sofia Sans Extra Condensed, Sofia Sans, Martian Mono, Pixelify Sans) and the type scale as [`Type`];
//! - [`icons`]: the 68 system icons drawn as vectors in any colour;
//! - [`mark`]: the Kybos mark as egui shapes, RGBA pixels and an SVG document;
//! - [`theme`]: egui styles for both themes;
//! - [`widgets`]: buttons, badges, label strips, switches, navigation items, progress bars, toasts and other components.
//!
//! Call [`install`] once at start-up, then [`theme::apply`] whenever the theme preference changes.

pub mod fonts;
pub mod icons;
pub mod mark;
pub mod theme;
pub mod tokens;
pub mod widgets;

pub use fonts::Type;
pub use icons::Icon;
pub use tokens::{Palette, Tone};

/// Installs the fonts and both theme styles into `ctx`.
pub fn install(ctx: &egui::Context) {
    fonts::install(ctx);
    theme::install(ctx);
}
