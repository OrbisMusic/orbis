//! Generated artwork for albums without a cover: ten line patterns drawn as SVG in the theme's
//! accent over a canvas-tinted backdrop, so they follow the theme and ship no image files.
use crate::theme::{Palette, lerp_rgba};
use gpui::Rgba;
use std::cell::Cell;
use std::f32::consts::PI;
use std::fmt::Write;

pub const PATTERN_COUNT: u8 = 10;
/// Luma gap kept between the lines and the backdrop.
const MIN_CONTRAST: f32 = 0.3;

thread_local! {
    /// (accent, canvas) of the palette the last frame used; covers have no palette parameter.
    static TINT: Cell<(u32, u32)> = const { Cell::new((0xcbb5ff, 0x101014)) };
}

fn hex(c: Rgba) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
}

/// Called once per frame by the app before any cover is built. Mod themes can set any colour, so the
/// backdrop is the first mostly-opaque page colour (a glass skin may leave `canvas` see-through).
pub fn set_tint(p: &Palette) {
    let base = [p.canvas, p.surface, p.card].into_iter().find(|c| c.a >= 0.5).unwrap_or(p.canvas);
    TINT.with(|t| t.set((hex(p.accent), hex(base))));
}

fn luma(c: Rgba) -> f32 {
    c.r * 0.299 + c.g * 0.587 + c.b * 0.114
}

pub fn tint() -> (u32, u32) {
    TINT.with(Cell::get)
}

pub fn pattern_index(seed: &str) -> u8 {
    (orbis_db::fnv1a(seed.as_bytes()) % u64::from(PATTERN_COUNT)) as u8
}

fn path(out: &mut String, d: &str, width: f32, opacity: f32, stroke: &str) {
    let _ = write!(out, r#"<path d="{d}" stroke="{stroke}" stroke-width="{width:.2}" stroke-opacity="{opacity:.2}"/>"#);
}

fn polyline(pts: impl Iterator<Item = (f32, f32)>) -> String {
    let mut d = String::new();
    for (i, (x, y)) in pts.enumerate() {
        let _ = write!(d, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
    }
    d
}

/// Pattern `idx` as a `side`×`side` SVG document (drawn in a 100-unit viewBox).
pub fn pattern_svg(idx: u8, accent: u32, canvas: u32, side: u32) -> String {
    let base = gpui::rgb(canvas);
    let light = luma(base) > 0.5;
    let edge = if light { gpui::rgb(0x000000) } else { gpui::rgb(0xffffff) };
    // A mod accent close to its canvas would draw invisible lines: push it away until they read.
    let raw = gpui::rgb(accent);
    let target = luma(base) + if light { -MIN_CONTRAST } else { MIN_CONTRAST };
    let short = if light { luma(raw) > target } else { luma(raw) < target };
    let acc = if short { lerp_rgba(raw, edge, ((target - luma(raw)) / (luma(edge) - luma(raw))).clamp(0.0, 1.0)) } else { raw };
    let accent = hex(acc);
    let bg0 = hex(lerp_rgba(base, acc, if light { 0.30 } else { 0.22 }));
    let bg1 = hex(lerp_rgba(base, acc, 0.04));
    let hi = format!("#{:06x}", hex(lerp_rgba(acc, edge, if light { 0.35 } else { 0.55 })));
    let a = format!("#{accent:06x}");
    let mut b = String::new();
    let glow = match idx {
        0 => (0.55, 0.45),
        1 => (0.72, 0.28),
        2 => (0.3, 0.7),
        3 => (0.5, 0.5),
        4 => (0.5, 0.5),
        5 => (0.85, 0.85),
        6 => (0.5, 0.95),
        7 => (0.5, 0.5),
        8 => (0.5, 0.5),
        _ => (0.35, 0.3),
    };
    match idx {
        // Silk ribbon: a fan of cubics twisting between two rails.
        0 => {
            for i in 0..40 {
                let u = i as f32 / 39.0;
                let s = (PI * u).sin();
                let d = format!(
                    "M-10 {:.1}C{:.1} {:.1} {:.1} {:.1} 112 {:.1}",
                    15.0 + 70.0 * u,
                    25.0 + 12.0 * u,
                    108.0 - 64.0 * u,
                    62.0 - 18.0 * u,
                    -6.0 + 44.0 * u + 12.0 * s,
                    72.0 - 48.0 * u
                );
                if i % 7 == 3 { path(&mut b, &d, 0.5, 0.35 + 0.5 * s, &hi) } else { path(&mut b, &d, 0.32, 0.12 + 0.5 * s, &a) }
            }
        }
        // Ripples spreading from the upper right.
        1 => {
            for k in 0..30 {
                let r = 4.0 + 4.4 * k as f32;
                let op = 0.06 + 0.6 * (1.0 - r / 136.0);
                let stroke = if k % 6 == 2 { &hi } else { &a };
                let _ = write!(b, r#"<circle cx="72" cy="28" r="{r:.1}" stroke="{stroke}" stroke-width="0.45" stroke-opacity="{op:.2}"/>"#);
            }
        }
        // Topographic contours.
        2 => {
            for k in 0..22 {
                let kf = k as f32;
                let d = polyline((0..=36).map(|j| {
                    let x = -5.0 + j as f32 * 3.2;
                    (x, 2.0 + 4.8 * kf + (2.5 + 0.3 * kf) * (x * 0.07 + kf * 0.35).sin() + 4.0 * (x * 0.023 + kf * 0.9).sin())
                }));
                path(&mut b, &d, 0.4, 0.12 + 0.5 * kf / 21.0, if k % 5 == 4 { &hi } else { &a });
            }
        }
        // Vinyl grooves around a label.
        3 => {
            for k in 0..30 {
                let r = 10.0 + 1.25 * k as f32;
                let op = if k % 2 == 0 { 0.22 } else { 0.42 };
                let _ = write!(b, r#"<circle cx="50" cy="50" r="{r:.2}" stroke="{a}" stroke-width="0.28" stroke-opacity="{op}"/>"#);
            }
            let _ = write!(b, r##"<circle cx="50" cy="50" r="8.5" fill="{a}" fill-opacity="0.55"/><circle cx="50" cy="50" r="1.3" fill="#{bg1:06x}"/>"##);
            path(&mut b, "M22 22A40 40 0 0 1 50 10", 1.4, 0.35, &hi);
        }
        // Orbits: the Orbis mark, multiplied.
        4 => {
            for k in 0..14 {
                let rot = k as f32 * 180.0 / 14.0;
                let (stroke, op) = if k == 3 { (&hi, 0.7) } else { (&a, 0.18 + 0.3 * (k as f32 / 13.0)) };
                let _ = write!(b, r#"<ellipse cx="50" cy="50" rx="44" ry="13" transform="rotate({rot:.1} 50 50)" stroke="{stroke}" stroke-width="0.35" stroke-opacity="{op:.2}"/>"#);
            }
        }
        // Halftone dots growing toward one corner.
        5 => {
            for gy in 0..16 {
                for gx in 0..16 {
                    let (x, y) = (3.0 + gx as f32 * 6.3, 3.0 + gy as f32 * 6.3);
                    let d = ((x - 92.0).hypot(y - 92.0) / 120.0).min(1.0);
                    let r = 2.7 * (1.0 - d);
                    if r > 0.2 {
                        let _ = write!(b, r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.2}" fill="{a}" fill-opacity="{:.2}"/>"#, 0.25 + 0.55 * (1.0 - d));
                    }
                }
            }
        }
        // Equaliser bars.
        6 => {
            for i in 0..28 {
                let fi = i as f32;
                let h = 10.0 + 58.0 * ((fi * 0.45).sin() * (fi * 0.17 + 0.6).cos()).abs();
                let x = 3.2 + fi * 3.45;
                let fill = if i % 9 == 4 { &hi } else { &a };
                let _ = write!(b, r#"<rect x="{x:.2}" y="{:.1}" width="1.9" height="{h:.1}" rx="0.95" fill="{fill}" fill-opacity="{:.2}"/>"#, 90.0 - h, 0.2 + 0.55 * h / 68.0);
            }
        }
        // Moiré of two ring sets.
        7 => {
            for (cx, cy, stroke) in [(38.0, 46.0, &a), (62.0, 54.0, &hi)] {
                for k in 0..28 {
                    let r = 3.0 + 3.2 * k as f32;
                    let _ = write!(b, r#"<circle cx="{cx}" cy="{cy}" r="{r:.1}" stroke="{stroke}" stroke-width="0.3" stroke-opacity="0.38"/>"#);
                }
            }
        }
        // Twin spirals.
        8 => {
            for (phase, stroke, op) in [(0.0, &a, 0.6), (PI, &hi, 0.35)] {
                let d = polyline((0..=340).map(|j| {
                    let t = j as f32 * 0.12;
                    let r = 1.15 * t;
                    (50.0 + r * (t + phase).cos(), 50.0 + r * (t + phase).sin())
                }));
                path(&mut b, &d, 0.45, op, stroke);
            }
        }
        // Aurora: diagonal sine bands.
        _ => {
            let _ = write!(b, r#"<g transform="rotate(-28 50 50)">"#);
            for k in 0..28 {
                let kf = k as f32;
                let d = polyline((0..=40).map(|j| {
                    let x = -30.0 + j as f32 * 4.0;
                    (x, -20.0 + 5.2 * kf + 6.0 * (x * 0.05 + kf * 0.22).sin())
                }));
                path(&mut b, &d, 0.4, 0.08 + 0.5 * (PI * kf / 27.0).sin(), if k % 7 == 5 { &hi } else { &a });
            }
            b.push_str("</g>");
        }
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 100 100"><defs><linearGradient id="b" x2="1" y2="1"><stop stop-color="#{bg0:06x}"/><stop offset="1" stop-color="#{bg1:06x}"/></linearGradient><radialGradient id="g" cx="{}" cy="{}" r="0.7"><stop stop-color="{a}" stop-opacity="0.4"/><stop offset="1" stop-color="{a}" stop-opacity="0"/></radialGradient></defs><rect width="100" height="100" fill="url(#b)"/><rect width="100" height="100" fill="url(#g)"/><g fill="none" stroke-linecap="round">{b}</g></svg>"##,
        glow.0, glow.1
    )
}

/// Rasterises a pattern to straight RGBA (the backdrop is opaque, so premultiplied == straight).
pub fn rasterize(idx: u8, accent: u32, canvas: u32, side: u32, cx: &gpui::App) -> Option<image::RgbaImage> {
    let svg = gpui::Image::from_bytes(gpui::ImageFormat::Svg, pattern_svg(idx, accent, canvas, side).into_bytes());
    // GPUI's SVG path keeps resvg's RGBA order (no BGRA swap), which is what `crop_to_aspect` expects.
    let img = svg.to_image_data(cx.svg_renderer()).ok()?;
    let size = img.size(0);
    image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, img.as_bytes(0)?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_is_well_formed_and_distinct() {
        let all: Vec<String> = (0..PATTERN_COUNT).map(|i| pattern_svg(i, 0xcbb5ff, 0x101014, 64)).collect();
        for (i, s) in all.iter().enumerate() {
            // The same parser GPUI rasterises with: a malformed pattern would be a blank cover.
            let tree = usvg::Tree::from_str(s, &usvg::Options::default()).unwrap_or_else(|e| panic!("pattern {i}: {e}"));
            assert!(tree.root().has_children() && !s.contains("NaN"), "pattern {i} draws nothing");
        }
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
        assert_ne!(pattern_svg(0, 0xcbb5ff, 0x101014, 64), pattern_svg(0, 0x7dd3fc, 0x101014, 64), "tint changes the art");
        for (acc, canvas) in [(0x101014, 0x101014), (0xf7f6fa, 0xf7f6fa), (0x2a2a30, 0x101014)] {
            let svg = pattern_svg(0, acc, canvas, 64);
            let stroke = svg.split("stroke=\"#").nth(1).map(|s| u32::from_str_radix(&s[..6], 16).unwrap()).unwrap();
            let gap = (luma(gpui::rgb(stroke)) - luma(gpui::rgb(canvas))).abs();
            assert!(gap >= MIN_CONTRAST - 0.01, "accent {acc:06x} on {canvas:06x} gives luma gap {gap}");
        }
        let used: std::collections::HashSet<u8> = (0..200).map(|i| pattern_index(&format!("album-{i}"))).collect();
        assert_eq!(used.len(), usize::from(PATTERN_COUNT));
    }

    #[test]
    fn see_through_canvas_falls_back_to_an_opaque_page_colour() {
        let mut p = Palette::from_theme(Default::default(), Default::default());
        p.canvas = Rgba { a: 0.0, ..gpui::rgb(0xffffff) };
        set_tint(&p);
        assert_eq!(tint(), (hex(p.accent), hex(p.surface)));
    }
}
