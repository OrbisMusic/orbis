mod drawing;

use super::thumbs::Thumbs;
use super::{Fit, Look, Turn};
pub(super) use drawing::{drawing, landed};
use gpui::{App, Bounds, Canvas, Corners, Pixels, RenderImage, Window, WindowId, canvas, px, radians, size};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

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
    /// A mod's own SVG, by the hash of its text (see `drawing`).
    Drawing(u64),
}

/// Decoded sources are kept briefly so a window resize (new aspect each frame) only re-crops.
/// Small on purpose: a genre photo is 800×450 (1.4 MB decoded), and a miss only costs a re-decode.
const MAX_SOURCES: usize = 12;
/// Aspect is bucketed to 1/64 so resizing doesn't make a new crop per pixel; the paint
/// stretches the crop by < 1%, which is invisible.
const ASPECT_STEPS: f32 = 64.0;
/// Embedded genre photos are large; covers never need more than this per side.
const MAX_SOURCE_SIDE: u32 = 1024;

#[derive(Default)]
struct CropCache {
    tick: u64,
    sources: HashMap<CoverSrc, (Option<Arc<image::RgbaImage>>, u64)>,
    /// Files being decoded off the UI thread.
    pending: std::collections::HashSet<CoverSrc>,
    /// Per window: each window's atlas releases only its own sprites.
    crops: HashMap<WindowId, Thumbs<(CoverSrc, u32)>>,
    drawings: drawing::Drawings,
}

/// Files decoded by the background executor, waiting for the UI thread's next paint to adopt them.
static DECODED: Mutex<Vec<(CoverSrc, Option<Arc<image::RgbaImage>>)>> = Mutex::new(Vec::new());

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

/// Assets and patterns, made on the UI thread (in memory, no disk); files go through `decode_file` off it.
fn load_source(src: &CoverSrc, cx: &App) -> Option<Arc<image::RgbaImage>> {
    let bytes = match src {
        CoverSrc::File(path) => return decode_file(path),
        CoverSrc::Asset(path) => cx.asset_source().load(path).ok()??.into_owned(),
        &CoverSrc::Pattern { idx, accent, canvas, side } => {
            return crate::cover_pattern::rasterize(idx, accent, canvas, side, cx).map(Arc::new);
        }
        CoverSrc::Drawing(_) => return None,
    };
    decode_bytes(&bytes)
}

/// Reads and decodes a cover file; it may sit on a slow network volume, so never during paint.
fn decode_file(path: &std::path::Path) -> Option<Arc<image::RgbaImage>> {
    decode_bytes(&crate::thumb_cache::read_regular_bounded(path, crate::thumb_cache::MAX_COVER_SRC_BYTES)?)
}

fn decode_bytes(bytes: &[u8]) -> Option<Arc<image::RgbaImage>> {
    let decoded = crate::thumb_cache::decode_bounded(bytes)?;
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
    /// `src` cut to `aspect` (width / height), or whole.
    fn get(&mut self, src: &CoverSrc, aspect: Option<f32>, window: &mut Window, cx: &App) -> Option<Arc<RenderImage>> {
        self.tick += 1;
        let tick = self.tick;
        // 0 is the whole picture.
        let bucket = aspect.map_or(0, |a| (a * ASPECT_STEPS).round().max(1.0) as u32);
        let key = (src.clone(), bucket);
        let win = window.window_handle().window_id();
        for (s, img) in std::mem::take(&mut *DECODED.lock().unwrap_or_else(PoisonError::into_inner)) {
            if self.pending.remove(&s) {
                evict_oldest(&mut self.sources, MAX_SOURCES);
                self.sources.insert(s, (img, tick));
            }
        }
        // A new window: what was made for windows closed since goes, their textures went with them.
        if !self.crops.contains_key(&win) {
            let open = cx.windows();
            self.crops.retain(|w, _| open.iter().any(|o| o.window_id() == *w));
        }
        if let Some(img) = self.crops.entry(win).or_default().get(&key) {
            return Some(img);
        }
        let source = match self.sources.get_mut(src) {
            Some((s, t)) => {
                *t = tick;
                s.clone()
            }
            None => {
                if let CoverSrc::File(path) = src {
                    // Painted on a later frame: `mark_ready` repaints the covers once the decode lands.
                    if self.pending.insert(src.clone()) {
                        let (src, path) = (src.clone(), path.clone());
                        cx.background_executor()
                            .spawn(async move {
                                let img = decode_file(&path);
                                DECODED.lock().unwrap_or_else(PoisonError::into_inner).push((src, img));
                                crate::thumb_cache::mark_ready();
                            })
                            .detach();
                    }
                    return None;
                }
                evict_oldest(&mut self.sources, MAX_SOURCES);
                // Failed decodes are cached too, so a broken file isn't re-read every frame.
                let s = load_source(src, cx);
                self.sources.insert(src.clone(), (s.clone(), tick));
                s
            }
        }?;
        let aspect = if bucket == 0 { source.width() as f32 / source.height() as f32 } else { bucket as f32 / ASPECT_STEPS };
        let cropped = crop_to_aspect(&source, aspect, matches!(src, CoverSrc::Pattern { .. }));
        let img = Arc::new(RenderImage::new([image::Frame::new(cropped)]));
        if self.crops.entry(win).or_default().insert(key, Arc::clone(&img)) {
            release_when_idle(window, win);
        }
        Some(img)
    }
}

/// Never release inside a frame: a cached view replays its sprite without painting, so a freed texture
/// would crash the atlas. Frame callbacks run before the next draw: mark what was painted so far, force
/// a full repaint (`refresh` disables view reuse), and flush on the frame after it.
fn release_when_idle(window: &Window, win: WindowId) {
    window.on_next_frame(move |window, _| {
        CROPS.with(|c| {
            if let Some(t) = c.borrow_mut().crops.get_mut(&win) {
                t.mark();
            }
        });
        window.refresh();
        window.on_next_frame(move |window, _| {
            CROPS.with(|c| {
                if let Some(t) = c.borrow_mut().crops.get_mut(&win) {
                    t.flush(|old| {
                        let _ = window.drop_image(old);
                    });
                }
            });
        });
    });
}

pub(super) fn invalidate_sources(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    CROPS.with(|c| {
        let mut cache = c.borrow_mut();
        for p in paths {
            cache.sources.remove(&CoverSrc::File(p.clone()));
            // A decode of the old file still in flight is dropped when it lands.
            cache.pending.remove(&CoverSrc::File(p.clone()));
        }
    });
}

/// `ObjectFit::Cover` image with real rounded corners, whatever is behind it.
/// GPUI 0.2 rounds the *scaled* image rect, so a cover image that overflows its box loses its
/// corners (the old fix painted the page colour over them, which broke on gradients). Here the
/// pixels are cropped to the box's aspect ratio and painted exactly into the box instead.
pub(super) fn rounded_cover(src: CoverSrc, radii: Corners<Pixels>, grayscale: bool) -> Canvas<()> {
    picture(src, Look { radii, grayscale, ..Look::default() })
}

/// Paints `src` into its box with real rounded corners.
pub(super) fn picture(src: CoverSrc, look: Look) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            if w < 1.0 || h < 1.0 {
                return;
            }
            let aspect = (look.fit == Fit::Cover).then_some(w / h);
            let Some(img) = CROPS.with(|c| c.borrow_mut().get(&src, aspect, window, cx)) else { return };
            let bounds = if look.fit == Fit::Contain { fitted(bounds, &img) } else { bounds };
            paint_turned(bounds, look.radii, img, look.grayscale, look.turn, window);
        },
    )
}

/// The largest box of `img`'s shape in the middle of `bounds`.
fn fitted(bounds: Bounds<Pixels>, img: &RenderImage) -> Bounds<Pixels> {
    let (iw, ih) = (img.size(0).width.0 as f32, img.size(0).height.0 as f32);
    let fit = (f32::from(bounds.size.width) / iw).min(f32::from(bounds.size.height) / ih);
    Bounds::centered_at(bounds.center(), size(px(iw * fit), px(ih * fit)))
}

fn paint_turned(bounds: Bounds<Pixels>, radii: Corners<Pixels>, img: Arc<RenderImage>, grayscale: bool, turn: Turn, window: &mut Window) {
    let radii = radii.clamp_radii_for_quad_size(bounds.size);
    // A picture that cannot be painted leaves its box empty.
    let _ = if turn == Turn::default() {
        window.paint_image(bounds, radii, img, 0, grayscale)
    } else if turn.scale.abs() < 1e-3 {
        Ok(())
    } else {
        window.paint_image_turned(bounds, radii, img, radians(turn.degrees.to_radians()), turn.scale)
    };
}
