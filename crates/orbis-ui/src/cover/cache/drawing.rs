//! Mods' drawings: SVG text rasterised off the UI thread at the size it shows, and kept with the covers.

use super::{CROPS, CoverSrc, CropCache, release_when_idle};
use crate::amp::float_paint::render_svg;
use gpui::{App, Bounds, Canvas, Corners, Pixels, RenderImage, SharedString, Window, WindowId, canvas, point, px, size};
use orbis_shell::SvgMarkup;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// An element of a mod, and the UI scale it is drawn at.
type Place = (SharedString, u32);
/// The drawing, and its width in device pixels.
type Key = (CoverSrc, u32);

/// Longest side of a drawing.
const MAX_SIDE: f32 = 4096.0;
/// What is on screen is never released, so past this many bytes nothing more is drawn.
const MAX_BYTES: usize = 96 * 1024 * 1024;
/// Places and broken drawings remembered.
const MAX_PLACES: usize = 1024;

struct Done {
    win: WindowId,
    place: Place,
    key: Key,
    img: Option<Arc<RenderImage>>,
}

/// Drawings finished off the UI thread, waiting for its next paint to adopt them.
#[derive(Default)]
struct Landing {
    done: Mutex<Vec<Done>>,
    fresh: AtomicBool,
}

/// `true` once after a drawing was finished, even if what showed it is gone and never adopts it.
pub(in crate::cover) fn landed() -> bool {
    CROPS.with(|c| c.borrow().drawings.landing.fresh.swap(false, Ordering::AcqRel))
}

#[derive(Default)]
pub(super) struct Drawings {
    /// What each place shows, so that a knob redrawn at another angle does not blink.
    shown: HashMap<Place, Key>,
    /// Places with a drawing under way: one at a time, so a dragged knob skips the angles it cannot keep up with.
    busy: HashSet<Place>,
    broken: HashSet<Key>,
    landing: Arc<Landing>,
}

/// Paints `svg` centred in its box, as large as fits.
pub(in crate::cover) fn drawing(place: SharedString, zoom: f32, svg: SvgMarkup) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let dots = window.scale_factor();
            let place = (place, (zoom * dots * 100.0) as u32);
            let width = (f32::from(bounds.size.width) * dots).round() as u32;
            if width == 0 || bounds.size.height <= px(0.0) {
                return;
            }
            let Some(img) = CROPS.with(|c| c.borrow_mut().drawing(place, &svg, width, window, cx)) else { return };
            let (iw, ih) = (img.size(0).width.0 as f32, img.size(0).height.0 as f32);
            let fit = (f32::from(bounds.size.width) / iw).min(f32::from(bounds.size.height) / ih);
            let (w, h) = (px(iw * fit), px(ih * fit));
            let at = point(bounds.origin.x + (bounds.size.width - w) / 2.0, bounds.origin.y + (bounds.size.height - h) / 2.0);
            let _ = window.paint_image(Bounds::new(at, size(w, h)), Corners::default(), img, 0, false);
        },
    )
}

/// Whether a drawing made `have` wide will do at `want`: a speaker that swells must not be drawn anew every frame.
fn close_enough(have: u32, want: u32) -> bool {
    let r = want as f32 / have.max(1) as f32;
    (0.7..=1.34).contains(&r)
}

impl CropCache {
    fn drawing(&mut self, place: Place, svg: &SvgMarkup, width: u32, window: &mut Window, cx: &App) -> Option<Arc<RenderImage>> {
        for Done { win, place, key, img } in std::mem::take(&mut *self.drawings.landing.done.lock().unwrap_or_else(PoisonError::into_inner)) {
            self.drawings.busy.remove(&place);
            if let Some(img) = img {
                if self.crops.entry(win).or_default().insert(key, img) {
                    release_when_idle(window, win);
                }
            } else {
                self.drawings.broken.insert(key);
            }
        }
        let win = window.window_handle().window_id();
        let Drawings { shown, busy, broken, landing } = &mut self.drawings;
        let thumbs = self.crops.entry(win).or_default();
        let last = shown.get(&place);
        let src = CoverSrc::Drawing(svg.hash());
        let key = last.filter(|k| k.0 == src && close_enough(k.1, width)).cloned().unwrap_or((src, width));
        if let Some(img) = thumbs.get(&key) {
            if last != Some(&key) {
                if shown.len() >= MAX_PLACES {
                    shown.clear();
                }
                shown.insert(place, key);
            }
            return Some(img);
        }
        let last = last.and_then(|k| thumbs.get(k));
        if broken.len() >= MAX_PLACES {
            broken.clear();
        }
        if !broken.contains(&key) && thumbs.bytes() < MAX_BYTES && busy.insert(place.clone()) {
            let (svg, renderer, width, landing) = (svg.text().clone(), cx.svg_renderer(), key.1, landing.clone());
            cx.background_executor()
                .spawn(async move {
                    let img = sized(&svg, width).and_then(|svg| render_svg(svg, |img| img.to_image_data(renderer.clone())));
                    landing.done.lock().unwrap_or_else(PoisonError::into_inner).push(Done { win, place, key, img });
                    landing.fresh.store(true, Ordering::Release);
                    crate::bg_cache::wake_ui();
                })
                .detach();
        }
        last
    }
}

/// `svg` in a frame that makes it `width` pixels wide, or smaller where a side would be too long.
fn sized(svg: &str, width: u32) -> Option<String> {
    // Without what a file may say before its root element, which cannot stand inside another.
    let svg = &svg[svg.find("<svg")?..];
    let size = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?.size();
    let (w, h) = (size.width(), size.height());
    let scale = (width as f32 / w).min(MAX_SIDE / w.max(h));
    let (pw, ph) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {w} {h}">{svg}</svg>"#))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_made_as_wide_as_it_shows() {
        let of = |svg: &str, width| sized(svg, width).map(|s| usvg::Tree::from_str(&s, &usvg::Options::default()).unwrap().size());
        let file = r#"<?xml version="1.0"?><!-- a file --><svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="9" height="9"/></svg>"#;
        let s = of(file, 200).unwrap();
        assert_eq!((s.width(), s.height()), (200.0, 100.0));
        // A sliver would be a kilometre high.
        let s = of(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1000000"/>"#, 500).unwrap();
        assert_eq!(s.height(), MAX_SIDE);
        assert!(sized("no picture", 10).is_none() && sized("<svg", 10).is_none());
    }

    #[test]
    fn a_swelling_speaker_keeps_its_drawing() {
        assert!(close_enough(100, 100) && close_enough(100, 128) && !close_enough(100, 200) && !close_enough(100, 40));
    }
}
