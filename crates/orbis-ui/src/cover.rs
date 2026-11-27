use crate::assets::icon_svg;
use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Path, Pixels, Rgba, SharedString, Styled,
    StyledImage, canvas, div, img, linear_color_stop, linear_gradient, point, px, rgb, rgba,
};
use std::f32::consts::PI;
use std::path::Path as FsPath;
use std::sync::Arc;

const COVER_GRADIENTS: &[(u32, u32)] = &[
    (0x2e236c, 0x5b3fd6),
    (0x0f3d4c, 0x1f8a70),
    (0x6b1d3a, 0xd95d39),
    (0x12264f, 0x2a6fd6),
    (0x4a1942, 0xa63a79),
    (0x173b2c, 0x3a8b5c),
    (0x5c2e14, 0xc87d28),
    (0x1b2d45, 0x3b7ea1),
    (0x591c2b, 0xb83b5e),
    (0x38205c, 0x8758c9),
    (0x0c3452, 0x1b8fb3),
    (0x6e2c1b, 0xd96b43),
    (0x2d3b24, 0x7a8f3a),
    (0x26174a, 0x6c42d9),
    (0x4f1320, 0xba2f4d),
    (0x153547, 0x2b918f),
];

const ANGLES: &[f32] = &[125.0, 135.0, 145.0, 160.0];
const ARC_SEGMENTS: usize = 12;

fn hash_seed(seed: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in seed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn cover_palette(seed: &str) -> (u32, u32, f32) {
    let h = hash_seed(seed);
    let (c1, c2) = COVER_GRADIENTS[(h as usize) % COVER_GRADIENTS.len()];
    let angle = ANGLES[((h >> 16) as usize) % ANGLES.len()];
    (c1, c2, angle)
}

/// GPU vector mask covering the 4 outer corner spandrels so cropped `ObjectFit::Cover`
/// images clip cleanly to exact circular corner radii in GPUI 0.2.
pub fn corner_mask(radius_px: f32, mask_color: Rgba) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let r = radius_px.min(w * 0.5).min(h * 0.5);
            if r <= 0.5 || w <= 0.0 || h <= 0.0 {
                return;
            }
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (x1, y1) = (x0 + w, y0 + h);
            let pad = 0.75_f32;
            let corners = [
                (x0 - pad, y0 - pad, x0 + r, y0 + r, PI, 1.5 * PI),
                (x1 + pad, y0 - pad, x1 - r, y0 + r, 1.5 * PI, 2.0 * PI),
                (x1 + pad, y1 + pad, x1 - r, y1 - r, 0.0, 0.5 * PI),
                (x0 - pad, y1 + pad, x0 + r, y1 - r, 0.5 * PI, PI),
            ];
            let s = point(0.0, 1.0);
            let mut path = Path::new(point(px(x0), px(y0)));
            for (kx, ky, cx, cy, a0, a1) in corners {
                let corner = point(px(kx), px(ky));
                for i in 0..ARC_SEGMENTS {
                    let t0 = a0 + (a1 - a0) * (i as f32 / ARC_SEGMENTS as f32);
                    let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / ARC_SEGMENTS as f32);
                    let p0 = point(px(cx + r * t0.cos()), px(cy + r * t0.sin()));
                    let p1 = point(px(cx + r * t1.cos()), px(cy + r * t1.sin()));
                    path.push_triangle((corner, p0, p1), (s, s, s));
                }
            }
            window.paint_path(path, mask_color);
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// Renders editorial photography for a known music genre, falling back to track artwork or gradient cover.
pub fn render_genre_cover(
    genre_name: &str,
    fallback_cover: Option<&FsPath>,
    seed: &str,
    logo_px: f32,
    radius_px: f32,
) -> AnyElement {
    if let Some(asset_path) = crate::genre_art::genre_asset_path(genre_name) {
        return img(SharedString::new_static(asset_path))
            .size_full()
            .rounded(px(radius_px))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element();
    }
    render_cover_fill(fallback_cover, seed, logo_px, radius_px)
}

/// Renders either the real cover image or a deterministic gradient cover with the Orbis logo.
pub fn render_cover_fill(cover_path: Option<&FsPath>, seed: &str, logo_px: f32, radius_px: f32) -> AnyElement {
    if let Some(path) = cover_path {
        return img(Arc::<FsPath>::from(path))
            .size_full()
            .rounded(px(radius_px))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element();
    }
    let (c1, c2, angle) = cover_palette(seed);
    div()
        .size_full()
        .rounded(px(radius_px))
        .bg(linear_gradient(
            angle,
            linear_color_stop(rgb(c1), 0.0),
            linear_color_stop(rgb(c2), 1.0),
        ))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg("orbit", logo_px, rgba(0xffffffe2)))
        .into_any_element()
}

/// Renders a full-bleed hero backdrop with either the mix artwork or a gradient + watermark Orbis logo.
pub fn render_hero_backdrop(cover_path: Option<&FsPath>, seed: &str, radius_px: f32) -> AnyElement {
    if let Some(path) = cover_path {
        return img(Arc::<FsPath>::from(path))
            .absolute()
            .inset_0()
            .size_full()
            .rounded(px(radius_px))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element();
    }
    let (c1, c2, angle) = cover_palette(seed);
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius_px))
        .bg(linear_gradient(
            angle,
            linear_color_stop(rgb(c1), 0.0),
            linear_color_stop(rgb(c2), 1.0),
        ))
        .child(
            div()
                .absolute()
                .right(px(56.0))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(icon_svg("orbit", 148.0, rgba(0xffffff28))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn fallback_cover_palette_is_deterministic_and_varied() {
        assert_eq!(cover_palette("local-fire"), cover_palette("local-fire"));
        let unique: HashSet<(u32, u32)> = (0..32)
            .map(|i| {
                let (c1, c2, _) = cover_palette(&format!("track-{i}"));
                (c1, c2)
            })
            .collect();
        assert!(unique.len() >= 8);
    }
}
