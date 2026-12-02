use gpui::{App, Bounds, Canvas, Corners, Pixels, RenderImage, Window, canvas};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum CoverSrc {
    File(PathBuf),
    Asset(&'static str),
    /// Generated cover art (`cover_pattern`), keyed by its tint so a theme change redraws it.
    Pattern {
        idx: u8,
        accent: u32,
        canvas: u32,
        side: u32,
    },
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
        &CoverSrc::Pattern { idx, accent, canvas, side } => {
            return crate::cover_pattern::rasterize(idx, accent, canvas, side, cx).map(Arc::new);
        }
    };
    let decoded = crate::thumb_cache::decode_bounded(&bytes)?;
    let decoded = if decoded.width().max(decoded.height()) > MAX_SOURCE_SIDE { decoded.thumbnail(MAX_SOURCE_SIDE, MAX_SOURCE_SIDE) } else { decoded };
    Some(Arc::new(decoded.to_rgba8()))
}

/// Crop of `src` to `aspect` (w/h), in GPUI's BGRA sprite order. Horizontally centred; vertically a photo
/// keeps the top quarter of the cut slack, so a tall photo in a wide hero keeps faces, not chests.
/// Generated patterns are drawn around their middle, so they are cut evenly instead.
pub(super) fn crop_to_aspect(src: &image::RgbaImage, aspect: f32, centred: bool) -> image::RgbaImage {
    let (sw, sh) = src.dimensions();
    let (cw, ch) = if sw as f32 / sh as f32 > aspect {
        (((sh as f32 * aspect).round() as u32).clamp(1, sw), sh)
    } else {
        (sw, ((sw as f32 / aspect).round() as u32).clamp(1, sh))
    };
    let mut out = image::imageops::crop_imm(src, (sw - cw) / 2, (sh - ch) / if centred { 2 } else { 4 }, cw, ch).to_image();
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
        let cropped = crop_to_aspect(&source, bucket as f32 / ASPECT_STEPS, matches!(src, CoverSrc::Pattern { .. }));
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
pub(super) fn rounded_cover(src: CoverSrc, radii: Corners<Pixels>, grayscale: bool) -> Canvas<()> {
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
