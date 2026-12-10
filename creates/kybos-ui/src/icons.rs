//! The DATUM icon set.
//!
//! Every icon is drawn on a 24-unit grid with a 2-unit stroke, butt caps and mitre joins, and takes any colour. The drawings are the SVG sources of the design system; a small path interpreter turns them into egui shapes once and caches the result.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

macro_rules! icons {
    ($($variant:ident => $name:literal : $svg:literal,)*) => {
        /// A system icon.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon {
            $(
                #[doc = concat!("`", $name, "`")]
                $variant,
            )*
        }

        impl Icon {
            /// Every icon.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// File name of the icon in the design system, without extension.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            const fn svg(self) -> &'static str {
                match self {
                    $(Self::$variant => $svg,)*
                }
            }
        }
    };
}

icons! {
    Menu => "menu": r#"<path d="M3 6h18M3 12h18M3 18h18"/>"#,
    Close => "close": r#"<path d="M5 5l14 14M19 5L5 19"/>"#,
    ChevronUp => "chevron-up": r#"<path d="M5 15l7-7 7 7"/>"#,
    ChevronDown => "chevron-down": r#"<path d="M5 9l7 7 7-7"/>"#,
    ChevronLeft => "chevron-left": r#"<path d="M15 5l-7 7 7 7"/>"#,
    ChevronRight => "chevron-right": r#"<path d="M9 5l7 7-7 7"/>"#,
    ArrowLeft => "arrow-left": r#"<path d="M21 12H5M11 5l-7 7 7 7"/>"#,
    ArrowRight => "arrow-right": r#"<path d="M3 12h16M13 5l7 7-7 7"/>"#,
    ArrowUpRight => "arrow-up-right": r#"<path d="M6 18L18 6M8 6h10v10"/>"#,
    More => "more": r#"<path d="M3 10h4v4H3zM10 10h4v4h-4zM17 10h4v4h-4z" fill="currentColor" stroke="none"/>"#,
    Plus => "plus": r#"<path d="M12 4v16M4 12h16"/>"#,
    Minus => "minus": r#"<path d="M4 12h16"/>"#,
    Check => "check": r#"<path d="M4 12l5 5L20 6"/>"#,
    Search => "search": r#"<circle cx="10" cy="10" r="6"/><path d="M14.5 14.5L21 21"/>"#,
    Copy => "copy": r#"<rect x="8" y="8" width="12" height="12"/><path d="M16 8V4H4v12h4"/>"#,
    Edit => "edit": r#"<path d="M4 20v-4L16 4l4 4L8 20H4z"/><path d="M13 7l4 4"/>"#,
    Trash => "trash": r#"<path d="M3 7h18M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6"/>"#,
    Download => "download": r#"<path d="M12 3v12M6 10l6 6 6-6M4 21h16"/>"#,
    Upload => "upload": r#"<path d="M12 17V5M6 10l6-6 6 6M4 21h16"/>"#,
    Filter => "filter": r#"<path d="M3 5h18l-7 8v7l-4-2v-5L3 5z"/>"#,
    Refresh => "refresh": r#"<path d="M20 4v5h-5"/><path d="M20 9l-2.3-2.7A8 8 0 1 0 17.7 17.7"/>"#,
    Link => "link": r#"<path d="M10 7H4v10h6M14 7h6v10h-6M8 12h8"/>"#,
    Sort => "sort": r#"<path d="M7 4v16M3 8l4-4 4 4M17 20V4M13 16l4 4 4-4"/>"#,
    Send => "send": r#"<path d="M3 4l18 8-18 8 3-8-3-8zM6 12h9"/>"#,
    Info => "info": r#"<rect x="3" y="3" width="18" height="18"/><path d="M12 11v6M12 7v2"/>"#,
    Warning => "warning": r#"<path d="M12 4l9 16H3L12 4z"/><path d="M12 10v4M12 15.5v2"/>"#,
    Danger => "danger": r#"<path d="M8 3h8l5 5v8l-5 5H8l-5-5V8l5-5z"/><path d="M12 7v6M12 15v2"/>"#,
    Success => "success": r#"<circle cx="12" cy="12" r="9"/><path d="M7.5 12.5l3 3 6-7"/>"#,
    Help => "help": r#"<circle cx="12" cy="12" r="9"/><path d="M9 10V7h6v4h-3v3M12 16v2"/>"#,
    Bell => "bell": r#"<path d="M6 17v-6a6 6 0 0 1 12 0v6M3 17h18M10 21h4"/>"#,
    Home => "home": r#"<path d="M3 11l9-8 9 8M5 10v11h14V10M10 21v-7h4v7"/>"#,
    User => "user": r#"<circle cx="12" cy="7" r="4"/><path d="M4 21v-7h16v7"/>"#,
    Users => "users": r#"<circle cx="9" cy="7" r="4"/><path d="M2 21v-7h14v7M15 3.5a4 4 0 0 1 0 7M19 14h3v7"/>"#,
    Settings => "settings": r#"<path d="M3 7h10M17 7h4M3 17h4M11 17h10"/><rect x="13" y="4" width="4" height="6"/><rect x="7" y="14" width="4" height="6"/>"#,
    Lock => "lock": r#"<rect x="4" y="10" width="16" height="11"/><path d="M8 10V7a4 4 0 0 1 8 0v3M12 14v3"/>"#,
    Unlock => "unlock": r#"<rect x="4" y="10" width="16" height="11"/><path d="M8 10V7a4 4 0 0 1 7.5-2M12 14v3"/>"#,
    Key => "key": r#"<circle cx="8" cy="16" r="4"/><path d="M11 13L21 3M17 7l3 3M14 10l2 2"/>"#,
    Shield => "shield": r#"<path d="M4 4h16v9l-8 8-8-8V4z"/><path d="M9 11l2 2 4-4"/>"#,
    Eye => "eye": r#"<path d="M2 12l5-6h10l5 6-5 6H7l-5-6z"/><circle cx="12" cy="12" r="3"/>"#,
    EyeOff => "eye-off": r#"<path d="M2 12l5-6h10l5 6-5 6H7l-5-6z"/><path d="M4 3l16 18"/>"#,
    Calendar => "calendar": r#"<rect x="3" y="5" width="18" height="16"/><path d="M3 10h18M8 2v5M16 2v5"/>"#,
    Clock => "clock": r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5h4"/>"#,
    File => "file": r#"<path d="M5 3h9l5 5v13H5V3z"/><path d="M14 3v5h5"/>"#,
    Folder => "folder": r#"<path d="M3 5h7l2 3h9v12H3V5z"/>"#,
    Image => "image": r#"<rect x="3" y="4" width="18" height="16"/><path d="M3 16l5-5 5 5 3-3 5 5"/><rect x="14" y="7" width="3" height="3" fill="currentColor" stroke="none"/>"#,
    Mail => "mail": r#"<rect x="3" y="5" width="18" height="14"/><path d="M3 6l9 7 9-7"/>"#,
    Phone => "phone": r#"<rect x="7" y="2" width="10" height="20"/><path d="M11 18h2"/>"#,
    Globe => "globe": r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c-3 2.5-4 5.5-4 9s1 6.5 4 9c3-2.5 4-5.5 4-9s-1-6.5-4-9z"/>"#,
    Box => "box": r#"<path d="M12 3l8 4v10l-8 4-8-4V7l8-4z"/><path d="M4 7l8 4 8-4M12 11v10"/>"#,
    Layers => "layers": r#"<path d="M12 4l9 5-9 5-9-5 9-5z"/><path d="M3 14l9 5 9-5"/>"#,
    Tag => "tag": r#"<path d="M3 3h9l9 9-9 9-9-9V3z"/><rect x="7" y="7" width="2" height="2" fill="currentColor" stroke="none"/>"#,
    Bookmark => "bookmark": r#"<path d="M6 3h12v18l-6-5-6 5V3z"/>"#,
    Flag => "flag": r#"<path d="M5 21V4h14l-3 4 3 4H5"/>"#,
    Bolt => "bolt": r#"<path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z"/>"#,
    Id => "id": r#"<rect x="2" y="5" width="20" height="14"/><rect x="5" y="9" width="5" height="6"/><path d="M13 10h6M13 14h4"/>"#,
    Sun => "sun": r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2"/>"#,
    Moon => "moon": r#"<path d="M20 14.5A8.5 8.5 0 1 1 9.5 4 7 7 0 0 0 20 14.5z"/>"#,
    ChartBar => "chart-bar": r#"<path d="M4 20v-9h4v9M10 20V4h4v16M16 20v-6h4v6M2 20h20"/>"#,
    ChartLine => "chart-line": r#"<path d="M3 3v18h18"/><path d="M7 15l4-5 3 3 6-7"/>"#,
    Grid => "grid": r#"<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/>"#,
    List => "list": r#"<path d="M9 6h12M9 12h12M9 18h12"/><path d="M3 5h2v2H3zM3 11h2v2H3zM3 17h2v2H3z" fill="currentColor" stroke="none"/>"#,
    Logout => "logout": r#"<path d="M10 4H4v16h6M9 12h12M17 8l4 4-4 4"/>"#,
    Login => "login": r#"<path d="M14 4h6v16h-6M3 12h12M11 8l4 4-4 4"/>"#,
    Crosshair => "crosshair": r#"<path d="M12 2v7M12 15v7M2 12h7M15 12h7"/><rect x="11" y="11" width="2" height="2" fill="currentColor" stroke="none"/>"#,
    Grip => "grip": r#"<path d="M7 4h3v3H7zM14 4h3v3h-3zM7 10.5h3v3H7zM14 10.5h3v3h-3zM7 17h3v3H7zM14 17h3v3h-3z" fill="currentColor" stroke="none"/>"#,
    Cookie => "cookie": r#"<path d="M12 3a9 9 0 1 0 9 9h-4V8h-5V3z"/><path d="M8 10h2v2H8zM9 15h2v2H9zM14 14h2v2h-2z" fill="currentColor" stroke="none"/>"#,
    Terminal => "terminal": r#"<path d="M4 6l6 6-6 6M12 18h8"/>"#,
    Panel => "panel": r#"<rect x="3" y="4" width="18" height="16"/><path d="M9 4v16"/>"#,
    Play => "play": r#"<path d="M7 4l13 8-13 8V4z"/>"#,
    Stop => "stop": r#"<rect x="6" y="6" width="12" height="12"/>"#,
}

/// A parsed drawing element in grid units.
#[derive(Debug, Clone, PartialEq)]
enum Prim {
    /// A stroked polyline.
    Stroke { points: Vec<Pos2>, closed: bool },
    /// A filled convex polygon.
    Fill { points: Vec<Pos2> },
}

fn cache() -> &'static HashMap<Icon, Vec<Prim>> {
    static CACHE: OnceLock<HashMap<Icon, Vec<Prim>>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Icon::ALL
            .iter()
            .map(|icon| (*icon, parse_svg(icon.svg())))
            .collect()
    })
}

/// Paints `icon` into `rect` in `color`.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / 24.0;
    let origin = rect.center() - Vec2::splat(12.0 * scale);
    let map = |p: &Pos2| origin + p.to_vec2() * scale;
    let stroke = Stroke::new((2.0 * scale).max(1.25), color);
    for prim in cache().get(&icon).map(Vec::as_slice).unwrap_or_default() {
        match prim {
            Prim::Stroke { points, closed } => {
                let points: Vec<Pos2> = points.iter().map(map).collect();
                if *closed {
                    painter.add(Shape::closed_line(points, stroke));
                } else {
                    painter.add(Shape::line(points, stroke));
                }
            }
            Prim::Fill { points } => {
                let points: Vec<Pos2> = points.iter().map(map).collect();
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            }
        }
    }
}

/// Shows an icon of `size` points as a non-interactive widget.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    response
}

// ---------------------------------------------------------------------------
// SVG subset interpreter
// ---------------------------------------------------------------------------

/// Parses the `<path>`, `<rect>` and `<circle>` elements of an icon.
fn parse_svg(svg: &str) -> Vec<Prim> {
    let mut prims = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find("/>") else {
            break;
        };
        let element = &rest[start + 1..start + end];
        rest = &rest[start + end + 2..];
        let (tag, attrs) = element.split_once(' ').unwrap_or((element, ""));
        let filled = attr(attrs, "fill") == Some("currentColor");
        let num = |name| {
            attr(attrs, name)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0)
        };
        match tag {
            "path" => {
                for (points, closed) in parse_path(attr(attrs, "d").unwrap_or_default()) {
                    prims.push(if filled {
                        Prim::Fill { points }
                    } else {
                        Prim::Stroke { points, closed }
                    });
                }
            }
            "rect" => {
                let (x, y, w, h) = (num("x"), num("y"), num("width"), num("height"));
                let points = vec![
                    pos2(x, y),
                    pos2(x + w, y),
                    pos2(x + w, y + h),
                    pos2(x, y + h),
                ];
                prims.push(if filled {
                    Prim::Fill { points }
                } else {
                    Prim::Stroke {
                        points,
                        closed: true,
                    }
                });
            }
            "circle" => {
                let center = pos2(num("cx"), num("cy"));
                let r = num("r");
                let points = (0..48_u8)
                    .map(|i| {
                        let angle = TAU * f32::from(i) / 48.0;
                        center + vec2(angle.cos(), angle.sin()) * r
                    })
                    .collect();
                prims.push(Prim::Stroke {
                    points,
                    closed: true,
                });
            }
            _ => {}
        }
    }
    prims
}

/// Value of attribute `name` in `attrs`.
fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = attrs.find(&needle)? + needle.len();
    let len = attrs[start..].find('"')?;
    attrs.get(start..start + len)
}

/// Splits path data into commands and numbers.
struct Tokens<'a> {
    rest: &'a str,
}

enum Token {
    Command(char),
    Number(f32),
}

impl Iterator for Tokens<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let first = self.rest.chars().next()?;
        if first.is_ascii_alphabetic() {
            self.rest = &self.rest[1..];
            return Some(Token::Command(first));
        }
        // A number: optional sign, digits with at most one dot, optional exponent. A second dot or a sign starts the next number.
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if matches!(bytes.first(), Some(b'-' | b'+')) {
            end += 1;
        }
        let mut seen_dot = false;
        while let Some(&b) = bytes.get(end) {
            match b {
                b'0'..=b'9' => end += 1,
                b'.' if !seen_dot => {
                    seen_dot = true;
                    end += 1;
                }
                b'e' | b'E' => {
                    end += 1;
                    if matches!(bytes.get(end), Some(b'-' | b'+')) {
                        end += 1;
                    }
                }
                _ => break,
            }
        }
        if end == 0 {
            // Not a number: skip the character.
            self.rest = &self.rest[first.len_utf8()..];
            return self.next();
        }
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(Token::Number(number.parse().unwrap_or(0.0)))
    }
}

/// Interprets SVG path data and returns its subpaths as polylines with a closed flag.
///
/// Supports `M L H V Z A C S` in absolute and relative form; arcs and curves are flattened.
fn parse_path(d: &str) -> Vec<(Vec<Pos2>, bool)> {
    let tokens: Vec<Token> = Tokens { rest: d }.collect();
    let mut subpaths = Vec::new();
    let mut current: Vec<Pos2> = Vec::new();
    let mut pos = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut last_control: Option<Pos2> = None;
    let mut command = 'M';
    let mut i = 0;

    let finish = |current: &mut Vec<Pos2>, subpaths: &mut Vec<(Vec<Pos2>, bool)>, closed: bool| {
        if current.len() > 1 {
            subpaths.push((std::mem::take(current), closed));
        } else {
            current.clear();
        }
    };

    while i < tokens.len() {
        if let Some(Token::Command(c)) = tokens.get(i) {
            command = *c;
            i += 1;
            if command.eq_ignore_ascii_case(&'z') {
                finish(&mut current, &mut subpaths, true);
                pos = start;
                last_control = None;
                continue;
            }
        }
        let count = match command.to_ascii_uppercase() {
            'H' | 'V' => 1,
            'M' | 'L' => 2,
            'S' => 4,
            'C' => 6,
            'A' => 7,
            _ => {
                i += 1;
                continue;
            }
        };
        let mut args = [0.0_f32; 7];
        for (slot, token) in args.iter_mut().zip(tokens.iter().skip(i).take(count)) {
            match token {
                Token::Number(n) => *slot = *n,
                Token::Command(_) => return subpaths,
            }
        }
        if tokens.len() < i + count {
            break;
        }
        i += count;
        let relative = command.is_ascii_lowercase();
        let point = |x: f32, y: f32| {
            if relative {
                pos + vec2(x, y)
            } else {
                pos2(x, y)
            }
        };
        match command.to_ascii_uppercase() {
            'M' => {
                finish(&mut current, &mut subpaths, false);
                pos = point(args[0], args[1]);
                start = pos;
                current.push(pos);
                // Further coordinate pairs after a move are line segments.
                command = if relative { 'l' } else { 'L' };
                last_control = None;
            }
            'L' => {
                pos = point(args[0], args[1]);
                current.push(pos);
                last_control = None;
            }
            'H' => {
                pos.x = if relative { pos.x + args[0] } else { args[0] };
                current.push(pos);
                last_control = None;
            }
            'V' => {
                pos.y = if relative { pos.y + args[0] } else { args[0] };
                current.push(pos);
                last_control = None;
            }
            'C' => {
                let c1 = point(args[0], args[1]);
                let c2 = point(args[2], args[3]);
                let end = point(args[4], args[5]);
                flatten_cubic(&mut current, pos, c1, c2, end);
                last_control = Some(c2);
                pos = end;
            }
            'S' => {
                let c1 = last_control.map_or(pos, |c| pos + (pos - c));
                let c2 = point(args[0], args[1]);
                let end = point(args[2], args[3]);
                flatten_cubic(&mut current, pos, c1, c2, end);
                last_control = Some(c2);
                pos = end;
            }
            'A' => {
                let end = point(args[5], args[6]);
                flatten_arc(
                    &mut current,
                    pos,
                    end,
                    args[0],
                    args[1],
                    args[3] != 0.0,
                    args[4] != 0.0,
                );
                pos = end;
                last_control = None;
            }
            _ => {}
        }
        if current.is_empty() {
            current.push(pos);
        }
    }
    finish(&mut current, &mut subpaths, false);
    subpaths
}

fn flatten_cubic(out: &mut Vec<Pos2>, p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2) {
    const STEPS: u8 = 16;
    for step in 1..=STEPS {
        let t = f32::from(step) / f32::from(STEPS);
        let u = 1.0 - t;
        let p = p0.to_vec2() * (u * u * u)
            + p1.to_vec2() * (3.0 * u * u * t)
            + p2.to_vec2() * (3.0 * u * t * t)
            + p3.to_vec2() * (t * t * t);
        out.push(p.to_pos2());
    }
}

/// Flattens an elliptical arc given in SVG endpoint form, for circular arcs without rotation, as used by the icon set.
///
/// Endpoint-to-centre conversion follows the SVG specification, appendix F.6.5.
fn flatten_arc(
    out: &mut Vec<Pos2>,
    from: Pos2,
    to: Pos2,
    rx: f32,
    ry: f32,
    large_arc: bool,
    sweep: bool,
) {
    let mut r = rx.abs().max(ry.abs());
    let half = (from - to) / 2.0;
    if r == 0.0 || half.length_sq() == 0.0 {
        out.push(to);
        return;
    }
    // Scale the radius up if the endpoints are too far apart for it.
    let lambda = half.length_sq() / (r * r);
    if lambda > 1.0 {
        r *= lambda.sqrt();
    }
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let numerator = (r * r - half.length_sq()).max(0.0);
    let coef = sign * (numerator / half.length_sq()).sqrt();
    let center_prime = vec2(half.y, -half.x) * coef;
    let center = center_prime + (from.to_vec2() + to.to_vec2()) / 2.0;
    let angle = |p: Vec2| p.y.atan2(p.x);
    let start = angle(from.to_vec2() - center);
    let mut delta = angle(to.to_vec2() - center) - start;
    if sweep && delta < 0.0 {
        delta += TAU;
    } else if !sweep && delta > 0.0 {
        delta -= TAU;
    }
    // Truncation is intended: the segment count only needs to be roughly proportional to the sweep.
    let steps = ((delta.abs() / TAU) * 48.0).ceil().max(2.0) as u16;
    for step in 1..=steps {
        let a = start + delta * f32::from(step) / f32::from(steps);
        out.push((center + vec2(a.cos(), a.sin()) * r).to_pos2());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses_to_something() {
        for icon in Icon::ALL {
            let prims = parse_svg(icon.svg());
            assert!(!prims.is_empty(), "{} is empty", icon.name());
            for prim in prims {
                let points = match prim {
                    Prim::Stroke { points, .. } | Prim::Fill { points } => points,
                };
                assert!(points.len() >= 2, "{}", icon.name());
                for p in points {
                    assert!(
                        (-1.0..=25.0).contains(&p.x) && (-1.0..=25.0).contains(&p.y),
                        "{} has a point outside the grid: {p:?}",
                        icon.name()
                    );
                }
            }
        }
    }

    #[test]
    fn tokenizer_splits_compact_numbers() {
        let numbers: Vec<f32> = Tokens {
            rest: "1.5-4.5.5,2e1",
        }
        .filter_map(|t| match t {
            Token::Number(n) => Some(n),
            Token::Command(_) => None,
        })
        .collect();
        assert_eq!(numbers, [1.5, -4.5, 0.5, 20.0]);
    }

    #[test]
    fn relative_and_closed_paths() {
        let paths = parse_path("M3 10h4v4H3zM10 10h4");
        assert_eq!(paths.len(), 2);
        assert!(paths[0].1);
        assert_eq!(
            paths[0].0,
            [
                pos2(3.0, 10.0),
                pos2(7.0, 10.0),
                pos2(7.0, 14.0),
                pos2(3.0, 14.0)
            ]
        );
        assert_eq!(paths[1].0, [pos2(10.0, 10.0), pos2(14.0, 10.0)]);
    }

    #[test]
    fn arcs_end_at_their_endpoint() {
        let paths = parse_path("M6 11a6 6 0 0 1 12 0");
        let last = *paths[0].0.last().unwrap();
        assert!((last - pos2(18.0, 11.0)).length() < 1e-3);
        // A clockwise half circle from (6, 11) to (18, 11) passes above the chord.
        assert!(paths[0].0.iter().any(|p| p.y < 6.0));
    }
}
