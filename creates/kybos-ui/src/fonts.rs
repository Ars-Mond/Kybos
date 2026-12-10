//! Typefaces and the DATUM type scale.
//!
//! Three working faces have one job each: Display (Sofia Sans Extra Condensed, uppercase) for titles and big numerals, Text (Sofia Sans) for everything a person reads or presses, and Mono (Martian Mono) for printed labels, IDs and timestamps. The glyph face (Pixelify Sans) is decoration only.
//!
//! The bundled files are variable fonts split into Latin, Latin Extended and Cyrillic subsets. egui cannot pick a weight per text run, so every weight in use is registered as its own family with fixed variation coordinates.

use std::sync::Arc;

use egui::epaint::text::{FontData, FontDefinitions, FontFamily, FontTweak, VariationCoords};
use egui::{FontId, RichText};

/// Display face at weight 900: page titles and hero lines.
pub const DISPLAY_BLACK: &str = "datum-display-900";
/// Display face at weight 800: section, card and dialog titles, figures.
pub const DISPLAY: &str = "datum-display-800";
/// Text face at weight 600: controls and field labels.
pub const TEXT_SEMIBOLD: &str = "datum-text-600";
/// Text face at weight 700: headings.
pub const TEXT_BOLD: &str = "datum-text-700";
/// Mono face at weight 500: printed labels.
pub const MONO_MEDIUM: &str = "datum-mono-500";
/// Glyph face at weight 700: decals and error codes.
pub const GLYPH: &str = "datum-glyph-700";

struct Face {
    name: &'static str,
    subsets: &'static [&'static [u8]],
}

const SOFIA_SANS: Face = Face {
    name: "SofiaSans",
    subsets: &[
        include_bytes!("../assets/fonts/SofiaSans-latin.ttf"),
        include_bytes!("../assets/fonts/SofiaSans-latin-ext.ttf"),
        include_bytes!("../assets/fonts/SofiaSans-cyrillic.ttf"),
    ],
};

const SOFIA_SANS_EXTRA_CONDENSED: Face = Face {
    name: "SofiaSansExtraCondensed",
    subsets: &[
        include_bytes!("../assets/fonts/SofiaSansExtraCondensed-latin.ttf"),
        include_bytes!("../assets/fonts/SofiaSansExtraCondensed-latin-ext.ttf"),
        include_bytes!("../assets/fonts/SofiaSansExtraCondensed-cyrillic.ttf"),
    ],
};

const MARTIAN_MONO: Face = Face {
    name: "MartianMono",
    subsets: &[
        include_bytes!("../assets/fonts/MartianMono-latin.ttf"),
        include_bytes!("../assets/fonts/MartianMono-latin-ext.ttf"),
        include_bytes!("../assets/fonts/MartianMono-cyrillic.ttf"),
    ],
};

const PIXELIFY_SANS: Face = Face {
    name: "PixelifySans",
    subsets: &[
        include_bytes!("../assets/fonts/PixelifySans-latin.ttf"),
        include_bytes!("../assets/fonts/PixelifySans-cyrillic.ttf"),
    ],
};

/// Registers `face` at weight `weight` and returns the font data keys of its subsets.
fn register(defs: &mut FontDefinitions, face: &Face, weight: f32) -> Vec<String> {
    face.subsets
        .iter()
        .enumerate()
        .map(|(index, bytes)| {
            let key = format!("{}-{weight}-{index}", face.name);
            let tweak = FontTweak {
                coords: VariationCoords::new([("wght", weight)]),
                ..FontTweak::default()
            };
            defs.font_data.insert(
                key.clone(),
                Arc::new(FontData::from_static(bytes).tweak(tweak)),
            );
            key
        })
        .collect()
}

/// Builds font definitions with the DATUM faces in front of egui's built-in fallbacks.
#[must_use]
pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |defs: &mut FontDefinitions, family: FontFamily, face: &Face, weight: f32| {
        let mut keys = register(defs, face, weight);
        keys.extend(fallback.iter().cloned());
        defs.families.insert(family, keys);
    };
    family(&mut defs, FontFamily::Proportional, &SOFIA_SANS, 400.0);
    family(&mut defs, FontFamily::Monospace, &MARTIAN_MONO, 400.0);
    family(&mut defs, named(TEXT_SEMIBOLD), &SOFIA_SANS, 600.0);
    family(&mut defs, named(TEXT_BOLD), &SOFIA_SANS, 700.0);
    family(
        &mut defs,
        named(DISPLAY),
        &SOFIA_SANS_EXTRA_CONDENSED,
        800.0,
    );
    family(
        &mut defs,
        named(DISPLAY_BLACK),
        &SOFIA_SANS_EXTRA_CONDENSED,
        900.0,
    );
    family(&mut defs, named(MONO_MEDIUM), &MARTIAN_MONO, 500.0);
    family(&mut defs, named(GLYPH), &PIXELIFY_SANS, 700.0);
    defs
}

/// Installs the DATUM fonts into `ctx`.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

fn named(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// A style of the DATUM type scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    /// 72 px display, landing and hero headlines.
    DisplayXl,
    /// 56 px display, page titles.
    DisplayL,
    /// 40 px display, section titles.
    DisplayM,
    /// 28 px display, card and dialog titles.
    DisplayS,
    /// 48 px display numerals for stat values.
    Figure,
    /// 24 px heading inside content.
    HeadingL,
    /// 19 px sub-heading.
    HeadingM,
    /// 16 px group and list title.
    HeadingS,
    /// 18 px lead paragraph.
    BodyL,
    /// 16 px body text.
    Body,
    /// 14 px dense interface and help text.
    BodyS,
    /// 13 px captions and meta.
    Caption,
    /// 15 px buttons, tabs, menu items, field labels.
    Control,
    /// 13 px small controls.
    ControlS,
    /// 11 px printed labels: strips, badges, table heads, status words.
    Label,
    /// 13 px numerals, IDs, timestamps.
    Data,
    /// 15 px large values inside forms.
    DataL,
    /// 32 px decal unit codes.
    GlyphM,
    /// 16 px small decal codes.
    GlyphS,
}

impl Type {
    /// Font size in points and family.
    #[must_use]
    pub fn font(self) -> FontId {
        let (size, family) = match self {
            Self::DisplayXl => (72.0, named(DISPLAY_BLACK)),
            Self::DisplayL => (56.0, named(DISPLAY_BLACK)),
            Self::DisplayM => (40.0, named(DISPLAY)),
            Self::DisplayS => (28.0, named(DISPLAY)),
            Self::Figure => (48.0, named(DISPLAY)),
            Self::HeadingL => (24.0, named(TEXT_BOLD)),
            Self::HeadingM => (19.0, named(TEXT_BOLD)),
            Self::HeadingS => (16.0, named(TEXT_BOLD)),
            Self::BodyL => (18.0, FontFamily::Proportional),
            Self::Body => (16.0, FontFamily::Proportional),
            Self::BodyS => (14.0, FontFamily::Proportional),
            Self::Caption => (13.0, FontFamily::Proportional),
            Self::Control => (15.0, named(TEXT_SEMIBOLD)),
            Self::ControlS => (13.0, named(TEXT_SEMIBOLD)),
            Self::Label => (11.0, named(MONO_MEDIUM)),
            Self::Data => (13.0, FontFamily::Monospace),
            Self::DataL => (15.0, named(MONO_MEDIUM)),
            Self::GlyphM => (32.0, named(GLYPH)),
            Self::GlyphS => (16.0, named(GLYPH)),
        };
        FontId::new(size, family)
    }

    /// Whether the style is set in capitals: display styles and printed labels.
    #[must_use]
    pub const fn uppercase(self) -> bool {
        matches!(
            self,
            Self::DisplayXl
                | Self::DisplayL
                | Self::DisplayM
                | Self::DisplayS
                | Self::Label
                | Self::GlyphM
                | Self::GlyphS
        )
    }

    /// Extra space between letters in points.
    #[must_use]
    pub const fn letter_spacing(self) -> f32 {
        match self {
            // 0.06 em at 11 px.
            Self::Label => 0.66,
            // 0.01 em at 28 px.
            Self::DisplayS => 0.28,
            // -0.01 em at 24 px.
            Self::HeadingL => -0.24,
            _ => 0.0,
        }
    }

    /// Text in this style, uppercased where the style requires it.
    #[must_use]
    pub fn rich(self, text: impl AsRef<str>) -> RichText {
        let text = text.as_ref();
        let text = if self.uppercase() {
            text.to_uppercase()
        } else {
            text.to_owned()
        };
        RichText::new(text)
            .font(self.font())
            .extra_letter_spacing(self.letter_spacing())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_family_is_defined() {
        let defs = definitions();
        for name in [
            DISPLAY,
            DISPLAY_BLACK,
            TEXT_SEMIBOLD,
            TEXT_BOLD,
            MONO_MEDIUM,
            GLYPH,
        ] {
            let keys = &defs.families[&named(name)];
            assert!(
                keys.iter().all(|k| defs.font_data.contains_key(k)),
                "{name}"
            );
        }
        assert!(defs.families[&FontFamily::Proportional][0].starts_with("SofiaSans-400"));
    }

    #[test]
    fn display_styles_are_uppercase() {
        assert_eq!(Type::DisplayM.rich("Builds").text(), "BUILDS");
        assert_eq!(Type::Body.rich("Builds").text(), "Builds");
    }
}
