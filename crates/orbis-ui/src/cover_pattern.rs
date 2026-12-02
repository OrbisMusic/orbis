//! Generated artwork for albums without a cover: ten variations of a stack of soft waves, drawn as SVG
//! in the theme's accent over a canvas-tinted backdrop, so they follow the theme and ship no image files.
use crate::theme::{Palette, lerp_rgba};
use gpui::Rgba;
use std::cell::Cell;
use std::fmt::Write;

pub const PATTERN_COUNT: u8 = 10;

/// One variation of the wave stack: (lines, freq, amp, slow, swell, drift, rot°, glow centre). Line `k`
/// follows `amp·sin(freq·x + k·drift) + swell·sin(slow·x + 2.6k·drift)`; the stack is turned by `rot`.
type Waves = (u8, f32, f32, f32, f32, f32, f32, (f32, f32));

/// 0–4: near-level contour stacks; 5–9: smooth diagonal sweeps (no swell, low drift, so lines never cross).
const WAVES: [Waves; PATTERN_COUNT as usize] = [
    (10, 0.07, 3.0, 0.023, 4.0, 0.7, 0.0, (0.3, 0.7)),
    (9, 0.05, 4.0, 0.03, 3.0, 0.5, -8.0, (0.7, 0.3)),
    (12, 0.09, 2.0, 0.02, 5.0, 0.45, 6.0, (0.5, 0.8)),
    (8, 0.06, 5.0, 0.015, 6.0, 0.9, 0.0, (0.2, 0.3)),
    (11, 0.06, 3.5, 0.04, 2.0, 0.25, -4.0, (0.25, 0.85)),
    (11, 0.05, 6.0, 0.02, 0.0, 0.22, -28.0, (0.35, 0.3)),
    (10, 0.04, 8.0, 0.02, 0.0, 0.15, -40.0, (0.6, 0.4)),
    (12, 0.055, 5.0, 0.02, 0.0, 0.2, 25.0, (0.3, 0.6)),
    (9, 0.045, 7.0, 0.02, 0.0, 0.3, 38.0, (0.7, 0.7)),
    (10, 0.06, 5.5, 0.02, 0.0, 0.18, -55.0, (0.5, 0.35)),
];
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
    (orbis_types::fnv1a(seed.as_bytes()) % u64::from(PATTERN_COUNT)) as u8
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
    let (lines, freq, amp, slow, swell, drift, rot, glow) = WAVES[usize::from(idx % PATTERN_COUNT)];
    let n = usize::from(lines);
    // A level stack fills the cover exactly; a turned one is made taller so its corners stay covered.
    let (top, span) = if rot.abs() < 10.0 { (0.0, 100.0) } else { (-15.0, 130.0) };
    let gap = span / n as f32;
    let _ = write!(b, r#"<g transform="rotate({rot} 50 50)">"#);
    for k in 0..n {
        let kf = k as f32;
        let d = polyline((0..=40).map(|j| {
            let x = -30.0 + j as f32 * 4.0;
            let y = top + gap * (kf + 0.5) + (amp + 0.3 * kf) * (x * freq + kf * drift).sin() + swell * (x * slow + kf * drift * 2.6).sin();
            (x, y)
        }));
        // Lines darken toward one side of the stack; every fourth one is the brighter highlight.
        let depth = if idx.is_multiple_of(2) { kf } else { (n - 1 - k) as f32 } / (n - 1) as f32;
        path(&mut b, &d, 0.7, 0.15 + 0.5 * depth, if k % 4 == 3 { &hi } else { &a });
    }
    b.push_str("</g>");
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
#[allow(clippy::unwrap_used)]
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
