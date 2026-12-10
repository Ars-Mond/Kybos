//! The Kybos mark, rasterised at run time for the window and the tray.
//!
//! The mark is an ink tile with a signal-coloured "K" built from straight segments on the 24-unit icon grid of the design system.

use egui::Color32;
use kybos_ui::tokens::LIGHT;

/// Side of the grid the mark is drawn on.
const GRID: f32 = 24.0;
/// Corner radius of the tile in grid units.
const TILE_RADIUS: f32 = 5.0;
/// Samples per pixel along each axis for anti-aliasing.
const SUPERSAMPLE: u32 = 4;

/// Convex polygons of the letter, in grid units, clockwise.
const LETTER: [&[(f32, f32)]; 3] = [
    // Stem.
    &[(6.0, 5.0), (9.6, 5.0), (9.6, 19.0), (6.0, 19.0)],
    // Upper arm.
    &[(9.6, 11.0), (15.0, 5.0), (19.4, 5.0), (9.6, 15.6)],
    // Lower leg.
    &[(12.0, 12.8), (14.6, 10.2), (19.4, 19.0), (15.2, 19.0)],
];

/// Renders the mark as straight (unpremultiplied) RGBA rows of `size` × `size` pixels.
pub(crate) fn rgba(size: u32) -> Vec<u8> {
    let tile = LIGHT.ink;
    let letter = LIGHT.signal;
    let side = usize::try_from(size).unwrap_or(0);
    let mut out = Vec::with_capacity(side * side * 4);
    let scale = GRID / size.max(1) as f32;
    let samples = (SUPERSAMPLE * SUPERSAMPLE) as f32;
    for y in 0..size {
        for x in 0..size {
            let mut in_tile = 0u32;
            let mut in_letter = 0u32;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let px = (x as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32) * scale;
                    let py = (y as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32) * scale;
                    if inside_tile(px, py) {
                        in_tile += 1;
                        if LETTER.iter().any(|poly| inside_convex(poly, px, py)) {
                            in_letter += 1;
                        }
                    }
                }
            }
            let coverage = in_tile as f32 / samples;
            let mix = if in_tile == 0 {
                0.0
            } else {
                in_letter as f32 / in_tile as f32
            };
            out.extend_from_slice(&blend(tile, letter, mix, coverage));
        }
    }
    out
}

/// Icon for the window title bar and task bar.
pub(crate) fn window_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    egui::IconData {
        rgba: rgba(SIZE),
        width: SIZE,
        height: SIZE,
    }
}

/// Icon for the notification area.
///
/// # Errors
///
/// Returns [`tray_icon::BadIcon`] if the platform rejects the pixel data.
pub(crate) fn tray_icon() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    const SIZE: u32 = 32;
    tray_icon::Icon::from_rgba(rgba(SIZE), SIZE, SIZE)
}

/// Paints the mark into `rect` with egui shapes, for use inside the window.
pub(crate) fn paint(painter: &egui::Painter, rect: egui::Rect) {
    let scale = rect.width().min(rect.height()) / GRID;
    let to_screen = |(x, y): (f32, f32)| rect.min + egui::vec2(x * scale, y * scale);
    // Truncation is intended: the corner radius is a whole number of points.
    let corner = (TILE_RADIUS * scale).round().clamp(0.0, 255.0) as u8;
    painter.rect_filled(
        egui::Rect::from_min_size(rect.min, egui::Vec2::splat(GRID * scale)),
        egui::CornerRadius::same(corner),
        LIGHT.ink,
    );
    for poly in LETTER {
        let points = poly.iter().copied().map(to_screen).collect();
        painter.add(egui::Shape::convex_polygon(
            points,
            LIGHT.signal,
            egui::Stroke::NONE,
        ));
    }
}

fn inside_tile(x: f32, y: f32) -> bool {
    let half = GRID / 2.0;
    let qx = ((x - half).abs() - (half - TILE_RADIUS)).max(0.0);
    let qy = ((y - half).abs() - (half - TILE_RADIUS)).max(0.0);
    qx * qx + qy * qy <= TILE_RADIUS * TILE_RADIUS
}

fn inside_convex(poly: &[(f32, f32)], x: f32, y: f32) -> bool {
    let next = poly.iter().cycle().skip(1);
    poly.iter()
        .zip(next)
        .all(|(&(ax, ay), &(bx, by))| (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.0)
}

fn blend(base: Color32, top: Color32, mix: f32, alpha: f32) -> [u8; 4] {
    let channel = |a: u8, b: u8| {
        let value = f32::from(a) * (1.0 - mix) + f32::from(b) * mix;
        // The value stays within 0..=255, so the conversion only drops the fraction.
        value.round().clamp(0.0, 255.0) as u8
    };
    [
        channel(base.r(), top.r()),
        channel(base.g(), top.g()),
        channel(base.b(), top.b()),
        (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_has_transparent_corners_and_an_opaque_body() {
        let size = 32;
        let pixels = rgba(size);
        assert_eq!(pixels.len(), 32 * 32 * 4);
        let alpha = |x: usize, y: usize| pixels[(y * 32 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(16, 2), 255);
        // The stem is signal-coloured.
        let stem = (16 * 32 + 10) * 4;
        assert_eq!(
            &pixels[stem..stem + 3],
            &[LIGHT.signal.r(), LIGHT.signal.g(), LIGHT.signal.b()]
        );
    }

    #[test]
    fn polygons_are_clockwise_in_screen_space() {
        for poly in LETTER {
            let (cx, cy) = poly
                .iter()
                .fold((0.0, 0.0), |(sx, sy), (x, y)| (sx + x, sy + y));
            let n = poly.len() as f32;
            assert!(inside_convex(poly, cx / n, cy / n));
        }
    }
}
