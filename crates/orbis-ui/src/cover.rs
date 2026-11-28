use crate::assets::icon_svg;
use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Path, Pixels, Rgba, SharedString, Styled,
    StyledImage, canvas, div, img, linear_color_stop, linear_gradient, point, px, rgb, rgba,
};
use std::f32::consts::PI;
use std::path::Path as FsPath;
use std::sync::Arc;

const COVER_GRADIENTS: &[(u32, u32)] = &[
    (0xddd6ee, 0xeae5f6),
    (0xd2e5de, 0xe2efe9),
    (0xedd9d1, 0xf5e7e1),
    (0xd3e1f0, 0xe3ecf6),
    (0xebd7e2, 0xf4e6ee),
    (0xd8e6d7, 0xe6f0e5),
    (0xebe0d0, 0xf4ece0),
    (0xd6dfe8, 0xe5ebf1),
    (0xe4d7e8, 0xefe6f2),
    (0xd0e6e9, 0xe1f0f2),
    (0xeee0d1, 0xf6ece1),
    (0xd8dcf0, 0xe7eaf7),
    (0xe0e8d5, 0xecf1e4),
    (0xebd9d9, 0xf4e7e7),
    (0xe1d8ee, 0xede7f5),
    (0xd3e6e4, 0xe3f0ef),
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

/// Renders either the `vImage`-cached 320px thumbnail or a deterministic gradient cover with the Orbis logo.
pub fn render_cover_fill(
    cover_path: Option<&FsPath>,
    seed: &str,
    logo_px: f32,
    radius_px: f32,
) -> AnyElement {
    if let Some(path) = cover_path {
        let thumb = crate::thumb_cache::resolve_thumbnail(path, false);
        return img(Arc::<FsPath>::from(thumb.as_path()))
            .size_full()
            .rounded(px(radius_px))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element();
    }
    let (c1, c2, angle) = cover_palette(seed);
    let base = rgb(c1);
    let logo_tint = Rgba {
        r: base.r * 0.44,
        g: base.g * 0.42,
        b: base.b * 0.48,
        a: 0.52,
    };
    div()
        .size_full()
        .rounded(px(radius_px))
        .bg(linear_gradient(
            angle,
            linear_color_stop(base, 0.0),
            linear_color_stop(rgb(c2), 1.0),
        ))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg("orbit", logo_px, logo_tint))
        .into_any_element()
}

/// Renders a full-bleed hero backdrop using a `vImage`-cached 1024px thumbnail or gradient fallback.
pub fn render_hero_backdrop(
    cover_path: Option<&FsPath>,
    seed: &str,
    radius_px: f32,
    zoom: f32,
) -> AnyElement {
    if let Some(path) = cover_path {
        let thumb = crate::thumb_cache::resolve_thumbnail(path, true);
        return img(Arc::<FsPath>::from(thumb.as_path()))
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
                .right(px(56.0 * zoom))
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .child(icon_svg("orbit", 148.0 * zoom, rgba(0xffffff28))),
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
