use crate::assets::icon_svg;
use gpui::{
    AnyElement, App, Bounds, Canvas, Corners, IntoElement, ParentElement, Pixels, RenderImage, Styled, Window,
    canvas, div, linear_color_stop, linear_gradient, px, rgb, rgba,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path as FsPath, PathBuf};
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

pub fn cover_palette(seed: &str) -> (u32, u32, f32) {
    let h = orbis_db::fnv1a(seed.as_bytes());
    let (c1, c2) = COVER_GRADIENTS[(h as usize) % COVER_GRADIENTS.len()];
    let angle = ANGLES[((h >> 16) as usize) % ANGLES.len()];
    (c1, c2, angle)
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum CoverSrc {
    File(PathBuf),
    Asset(&'static str),
}

/// Decoded sources are kept briefly so a window resize (new aspect each frame) only re-crops.
/// Small on purpose: a genre photo is 800×450 (1.4 MB decoded), and a miss only costs a re-decode.
const MAX_SOURCES: usize = 12;
/// Byte budget for crops: each is held once in RAM (`RenderImage`) and once in the GPU atlas,
/// so real cost is ~2x this. Evicted crops are dropped from the atlas.
const MAX_CROP_BYTES: usize = 64 * 1024 * 1024;
/// Aspect is bucketed to 1/64 so resizing doesn't make a new crop per pixel; the paint
/// stretches the crop by < 1%, which is invisible.
const ASPECT_STEPS: f32 = 64.0;
/// Embedded genre photos are large; covers never need more than this per side.
const MAX_SOURCE_SIDE: u32 = 1024;

#[derive(Default)]
struct CropCache {
    tick: u64,
    sources: HashMap<CoverSrc, (Option<Arc<image::RgbaImage>>, u64)>,
    crops: HashMap<(CoverSrc, u32), (Arc<RenderImage>, u64)>,
    crop_bytes: usize,
}

fn image_bytes(img: &RenderImage) -> usize {
    img.as_bytes(0).map_or(0, <[u8]>::len)
}

thread_local! {
    static CROPS: RefCell<CropCache> = RefCell::new(CropCache::default());
}

fn evict_oldest<K: Clone + Eq + std::hash::Hash, V>(map: &mut HashMap<K, (V, u64)>, cap: usize) -> Option<V> {
    if map.len() < cap {
        return None;
    }
    let oldest = map.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone())?;
    map.remove(&oldest).map(|(v, _)| v)
}

fn load_source(src: &CoverSrc, cx: &App) -> Option<Arc<image::RgbaImage>> {
    let bytes = match src {
        CoverSrc::File(path) => crate::thumb_cache::read_regular_bounded(path, crate::thumb_cache::MAX_COVER_SRC_BYTES)?,
        CoverSrc::Asset(path) => cx.asset_source().load(path).ok()??.into_owned(),
    };
    let decoded = crate::thumb_cache::decode_bounded(&bytes)?;
    let decoded = if decoded.width().max(decoded.height()) > MAX_SOURCE_SIDE {
        decoded.thumbnail(MAX_SOURCE_SIDE, MAX_SOURCE_SIDE)
    } else {
        decoded
    };
    Some(Arc::new(decoded.to_rgba8()))
}

/// Crop of `src` to `aspect` (w/h), in GPUI's BGRA sprite order. Horizontally centred; vertically it
/// keeps the top quarter of the cut slack, so a tall photo in a wide hero keeps faces, not chests.
fn crop_to_aspect(src: &image::RgbaImage, aspect: f32) -> image::RgbaImage {
    let (sw, sh) = src.dimensions();
    let (cw, ch) = if sw as f32 / sh as f32 > aspect {
        (((sh as f32 * aspect).round() as u32).clamp(1, sw), sh)
    } else {
        (sw, ((sw as f32 / aspect).round() as u32).clamp(1, sh))
    };
    let mut out = image::imageops::crop_imm(src, (sw - cw) / 2, (sh - ch) / 4, cw, ch).to_image();
    for px in out.pixels_mut() {
        px.0.swap(0, 2);
    }
    out
}

impl CropCache {
    fn get(&mut self, src: &CoverSrc, aspect: f32, window: &mut Window, cx: &App) -> Option<Arc<RenderImage>> {
        self.tick += 1;
        let tick = self.tick;
        let bucket = (aspect * ASPECT_STEPS).round().max(1.0) as u32;
        let key = (src.clone(), bucket);
        if let Some((img, t)) = self.crops.get_mut(&key) {
            *t = tick;
            return Some(Arc::clone(img));
        }
        let source = match self.sources.get_mut(src) {
            Some((s, t)) => {
                *t = tick;
                s.clone()
            }
            None => {
                evict_oldest(&mut self.sources, MAX_SOURCES);
                // Failed decodes are cached too, so a broken file isn't re-read every frame.
                let s = load_source(src, cx);
                self.sources.insert(src.clone(), (s.clone(), tick));
                s
            }
        }?;
        let cropped = crop_to_aspect(&source, bucket as f32 / ASPECT_STEPS);
        let img = Arc::new(RenderImage::new([image::Frame::new(cropped)]));
        let bytes = image_bytes(&img);
        while self.crop_bytes + bytes > MAX_CROP_BYTES {
            // cap 0 = always evict the oldest; None once the map is empty.
            let Some(old) = evict_oldest(&mut self.crops, 0) else { break };
            self.crop_bytes -= image_bytes(&old);
            // shortcut: frees the sprite in this window's atlas only; a crop also shown in another
            // window (mini player) stays in that atlas until the window closes.
            let _ = window.drop_image(old);
        }
        self.crop_bytes += bytes;
        self.crops.insert(key, (Arc::clone(&img), tick));
        Some(img)
    }
}

/// `ObjectFit::Cover` image with real rounded corners, whatever is behind it.
/// GPUI 0.2 rounds the *scaled* image rect, so a cover image that overflows its box loses its
/// corners (the old fix painted the page colour over them, which broke on gradients). Here the
/// pixels are cropped to the box's aspect ratio and painted exactly into the box instead.
fn rounded_cover(src: CoverSrc, radii: Corners<Pixels>, grayscale: bool) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            if w < 1.0 || h < 1.0 {
                return;
            }
            let Some(img) = CROPS.with(|c| c.borrow_mut().get(&src, w / h, window, cx)) else { return };
            let radii = radii.clamp_radii_for_quad_size(bounds.size);
            let _ = window.paint_image(bounds, radii, img, 0, grayscale);
        },
    )
}

fn gradient_cover(seed: &str, logo_px: f32, radii: Corners<Pixels>) -> gpui::Div {
    let (c1, c2, angle) = cover_palette(seed);
    let base = rgb(c1);
    let logo_tint = gpui::Rgba { r: base.r * 0.44, g: base.g * 0.42, b: base.b * 0.48, a: 0.52 };
    div()
        .size_full()
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_br(radii.bottom_right)
        .rounded_bl(radii.bottom_left)
        .bg(linear_gradient(angle, linear_color_stop(base, 0.0), linear_color_stop(rgb(c2), 1.0)))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg("orbit", logo_px, logo_tint))
}

/// Renders editorial photography for a known music genre, falling back to track artwork or gradient cover.
pub fn render_genre_cover(genre_name: &str, fallback_cover: Option<&FsPath>, seed: &str, logo_px: f32, radius: Pixels) -> AnyElement {
    if let Some(asset_path) = crate::genre_art::genre_asset_path(genre_name) {
        return rounded_cover(CoverSrc::Asset(asset_path), Corners::all(radius), false).size_full().into_any_element();
    }
    // Album-art fallback is desaturated to match the black-and-white genre photography.
    cover_fill(fallback_cover, seed, logo_px, Corners::all(radius), true)
}

/// Renders either the `vImage`-cached 320px thumbnail or a deterministic gradient cover with the Orbis logo.
pub fn render_cover_fill(cover_path: Option<&FsPath>, seed: &str, logo_px: f32, radius: Pixels) -> AnyElement {
    render_cover_fill_corners(cover_path, seed, logo_px, Corners::all(radius))
}

/// Same as [`render_cover_fill`] with per-corner radii (mosaic tiles round only their outer corner).
pub fn render_cover_fill_corners(cover_path: Option<&FsPath>, seed: &str, logo_px: f32, radii: Corners<Pixels>) -> AnyElement {
    cover_fill(cover_path, seed, logo_px, radii, false)
}

fn cover_fill(cover_path: Option<&FsPath>, seed: &str, logo_px: f32, radii: Corners<Pixels>, grayscale: bool) -> AnyElement {
    match cover_path {
        Some(path) => {
            let thumb = crate::thumb_cache::resolve_thumbnail(path, false);
            rounded_cover(CoverSrc::File(thumb), radii, grayscale).size_full().into_any_element()
        }
        None => gradient_cover(seed, logo_px, radii).into_any_element(),
    }
}

/// A mod `image` node: cover-fit with the node's own corner radius.
pub fn render_cover_image(path: PathBuf, radius: Pixels) -> AnyElement {
    rounded_cover(CoverSrc::File(path), Corners::all(radius), false).size_full().into_any_element()
}

/// A mix's square artwork: its own cover when it has one, else its bundled backdrop.
pub fn render_mix_art(mix: &orbis_types::Mix, seed: &str, logo_px: f32, radius: Pixels) -> AnyElement {
    match crate::genre_art::MIX_ART.get(usize::from(mix.art)).filter(|_| mix.cover_path.is_none()) {
        Some(asset) => rounded_cover(CoverSrc::Asset(asset), Corners::all(radius), false).size_full().into_any_element(),
        None => render_cover_fill(mix.cover_path.as_deref(), seed, logo_px, radius),
    }
}

/// Full-bleed hero backdrop for a mix: its own cover when it has one, else its bundled backdrop.
pub fn render_mix_backdrop(mix: &orbis_types::Mix, seed: &str, radius: Pixels) -> AnyElement {
    match crate::genre_art::MIX_ART.get(usize::from(mix.art)).filter(|_| mix.cover_path.is_none()) {
        Some(asset) => rounded_cover(CoverSrc::Asset(asset), Corners::all(radius), false).absolute().inset_0().into_any_element(),
        None => render_hero_backdrop(mix.cover_path.as_deref(), seed, radius),
    }
}

/// Album and artist heroes share one height so moving between them doesn't jump.
pub const fn hero_height(stacked: bool) -> f32 {
    if stacked { 420.0 } else { 440.0 }
}

/// Renders a full-bleed hero backdrop using a `vImage`-cached 1024px thumbnail or gradient fallback.
pub fn render_hero_backdrop(cover_path: Option<&FsPath>, seed: &str, radius: Pixels) -> AnyElement {
    if let Some(path) = cover_path {
        let thumb = crate::thumb_cache::resolve_thumbnail(path, true);
        return rounded_cover(CoverSrc::File(thumb), Corners::all(radius), false).absolute().inset_0().into_any_element();
    }
    let (c1, c2, angle) = cover_palette(seed);
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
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
    fn crop_matches_box_aspect_and_keeps_the_centre() {
        let mut src = image::RgbaImage::new(400, 200);
        src.put_pixel(200, 100, image::Rgba([1, 2, 3, 255]));
        let sq = crop_to_aspect(&src, 1.0);
        assert_eq!(sq.dimensions(), (200, 200));
        assert_eq!(sq.get_pixel(100, 100).0, [3, 2, 1, 255], "centre kept, swapped to BGRA");
        assert_eq!(crop_to_aspect(&src, 4.0).dimensions(), (400, 100));
        let mut tall = image::RgbaImage::new(100, 300);
        tall.put_pixel(50, 62, image::Rgba([9, 0, 0, 255]));
        let wide = crop_to_aspect(&tall, 2.0);
        assert_eq!(wide.dimensions(), (100, 50));
        assert_eq!(wide.get_pixel(50, 0).0, [0, 0, 9, 255], "vertical cut starts at a quarter of the 250px slack");
        assert_eq!(crop_to_aspect(&image::RgbaImage::new(1, 1), 3.0).dimensions(), (1, 1));
    }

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
