//! Embla-style hold-and-drag for the home carousels (hero mix + shelf).
use crate::state::OrbisApp;
use gpui::Pixels;
use std::time::{Duration, Instant};

/// Below this many logical px a press is still a click, not a drag.
const CLICK_SLOP: f32 = 6.0;
/// A hero swipe past this many logical px flips to the neighbour mix.
const HERO_FLIP_PX: f32 = 60.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CarouselKind {
    Hero,
    Shelf,
}

#[derive(Clone, Copy, Debug)]
pub struct CarouselSettle {
    pub seq: u64,
    pub from_px: f32,
    pub from_idx: usize,
    pub started_at: Instant,
}

#[derive(Clone, Copy, Debug)]
pub struct CarouselDrag {
    pub kind: CarouselKind,
    start_x: f32,
    /// Logical (unzoomed) px the pointer moved since the press.
    pub dx: f32,
}

impl CarouselDrag {
    pub fn moved(&self) -> bool {
        self.dx.abs() > CLICK_SLOP
    }
}

/// Visible width of the Home hero carousel: bleeds into the right page padding when > 1 slide exists so slide 2 sits flush against the right edge.
pub(crate) fn hero_viewport_w(cw: f32, main_pad_x: f32, mix_count: usize) -> f32 {
    if mix_count > 1 { cw + main_pad_x } else { cw }
}

/// (slide_w, gap) for the Home hero carousel; leaves a peek of the next slide when > 1 slide exists.
pub(crate) fn hero_layout(hero_w: f32, mix_count: usize) -> (f32, f32) {
    if mix_count <= 1 {
        return (hero_w, 0.0);
    }
    let gap = 14.0;
    let peek = if hero_w < 680.0 { 80.0 } else { 160.0 };
    ((hero_w - peek - gap).max(200.0), gap)
}

/// Track scroll position (px) for hero slide `idx`, clamped so the last slide aligns to the right edge.
pub(crate) fn hero_scroll_x(idx: usize, last: usize, hero_w: f32) -> f32 {
    if last == 0 {
        return 0.0;
    }
    let (slide_w, gap) = hero_layout(hero_w, last + 1);
    let step = slide_w + gap;
    let max_scroll = (last as f32 * step - (hero_w - slide_w)).max(0.0);
    (idx as f32 * step).min(max_scroll)
}

/// Slides to move for a released drag: whole `step_px` units, but any swipe past
/// `min_px` moves at least one (swipe left = forward).
fn release_steps(dx: f32, step_px: f32, min_px: f32) -> isize {
    let n = (-dx / step_px.max(1.0)).round() as isize;
    if n == 0 && dx.abs() > min_px { if dx < 0.0 { 1 } else { -1 } } else { n }
}

/// Rubber-bands the visual offset when there is nothing further in that direction.
pub fn visual_dx(dx: f32, at_start: bool, at_end: bool) -> f32 {
    if (dx > 0.0 && at_start) || (dx < 0.0 && at_end) { dx * 0.3 } else { dx }
}

impl OrbisApp {
    pub fn begin_carousel_drag(&mut self, kind: CarouselKind, x: Pixels) {
        match kind {
            CarouselKind::Hero => self.hero_settle = None,
            CarouselKind::Shelf => self.shelf_settle = None,
        }
        self.carousel_drag = Some(CarouselDrag { kind, start_x: f32::from(x), dx: 0.0 });
    }

    pub fn drag_carousel_to(&mut self, x: Pixels, zoom: f32) {
        if let Some(d) = self.carousel_drag.as_mut() {
            d.dx = (f32::from(x) - d.start_x) / zoom.max(0.01);
        }
    }

    /// Ends the drag and snaps to the slide it was released on with an ease-out settle.
    pub fn finish_carousel_drag(&mut self) -> bool {
        let Some(d) = self.carousel_drag.take() else { return false };
        if !d.moved() {
            return false;
        }
        match d.kind {
            CarouselKind::Hero => {
                let last = self.hero_mix_indices().len().saturating_sub(1);
                let cur = self.session.feature_index.min(last);
                let next = cur.saturating_add_signed(release_steps(d.dx, f32::MAX, HERO_FLIP_PX)).min(last);
                let clamped = visual_dx(d.dx, cur == 0, cur >= last);
                let hw = hero_viewport_w(self.layout.content_w, self.layout.main_pad_x, last + 1);
                let from_px = clamped + (hero_scroll_x(next, last, hw) - hero_scroll_x(cur, last, hw));
                if next != cur {
                    self.session.feature_index = next;
                    self.persist();
                }
                self.push_settle(CarouselKind::Hero, from_px, cur);
            }
            CarouselKind::Shelf => {
                let cols = self.layout.shelf_cols().max(1);
                let rows = self.session.slots.clamped_shelf_rows();
                let max_offset = usize::try_from(self.pages.shelf.total().unwrap_or(0)).unwrap_or(usize::MAX).div_ceil(rows).saturating_sub(cols);
                // Measured by the shelf; falls back to the main content width before the first paint.
                let card_w = if self.shelf_step_px > 0.0 { self.shelf_step_px } else { self.layout.content_w / cols as f32 };
                let cur = self.shelf_offset.min(max_offset);
                let next = cur.saturating_add_signed(release_steps(d.dx, card_w, card_w * 0.25)).min(max_offset);
                let clamped = visual_dx(d.dx, cur == 0, cur >= max_offset);
                let from_px = clamped + (next as isize - cur as isize) as f32 * card_w;
                self.shelf_offset = next;
                self.push_settle(CarouselKind::Shelf, from_px, cur);
            }
        }
        true
    }

    pub fn set_hero_slide(&mut self, target: usize) {
        let last = self.hero_mix_indices().len().saturating_sub(1);
        let cur = self.session.feature_index.min(last);
        let next = target.min(last);
        if next == cur {
            return;
        }
        let hw = hero_viewport_w(self.layout.content_w, self.layout.main_pad_x, last + 1);
        let from_px = hero_scroll_x(next, last, hw) - hero_scroll_x(cur, last, hw);
        self.session.feature_index = next;
        self.persist();
        self.push_settle(CarouselKind::Hero, from_px, cur);
    }

    pub fn step_shelf(&mut self, step: isize, max_offset: usize) -> bool {
        let cur = self.shelf_offset.min(max_offset);
        let next = cur.saturating_add_signed(step).min(max_offset);
        if next == cur {
            return false;
        }
        let cols = self.layout.shelf_cols().max(1);
        let card_w = if self.shelf_step_px > 0.0 { self.shelf_step_px } else { self.layout.content_w / cols as f32 };
        self.shelf_offset = next;
        self.push_settle(CarouselKind::Shelf, (next as isize - cur as isize) as f32 * card_w, cur);
        true
    }

    fn push_settle(&mut self, kind: CarouselKind, from_px: f32, from_idx: usize) {
        if from_px.abs() < 0.5 {
            return;
        }
        self.carousel_seq = self.carousel_seq.wrapping_add(1);
        let s = Some(CarouselSettle { seq: self.carousel_seq, from_px, from_idx, started_at: Instant::now() });
        match kind {
            CarouselKind::Hero => self.hero_settle = s,
            CarouselKind::Shelf => self.shelf_settle = s,
        }
    }

    pub fn active_settle(&self, kind: CarouselKind, dur: Duration) -> Option<CarouselSettle> {
        let s = match kind {
            CarouselKind::Hero => self.hero_settle,
            CarouselKind::Shelf => self.shelf_settle,
        }?;
        (s.started_at.elapsed() < dur).then_some(s)
    }

    /// Current visual drag offset for `kind`, in logical px (0 when not dragging it).
    pub fn carousel_dx(&self, kind: CarouselKind) -> f32 {
        self.carousel_drag.filter(|d| d.kind == kind && d.moved()).map_or(0.0, |d| d.dx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_steps_snaps_and_flicks() {
        assert_eq!(release_steps(-250.0, 200.0, 50.0), 1);
        assert_eq!(release_steps(-320.0, 200.0, 50.0), 2);
        assert_eq!(release_steps(60.0, 200.0, 50.0), -1); // short flick still moves
        assert_eq!(release_steps(30.0, 200.0, 50.0), 0);
        assert_eq!(release_steps(-70.0, f32::MAX, 60.0), 1); // hero: one at a time
        assert!((visual_dx(100.0, true, false) - 30.0).abs() < 1e-3);
        assert_eq!(visual_dx(-100.0, true, false), -100.0);
    }

    #[test]
    fn hero_peek_layout_leaves_gap_and_aligns_last_slide_to_right_edge() {
        assert_eq!(hero_viewport_w(964.0, 36.0, 1), 964.0);
        assert_eq!(hero_viewport_w(964.0, 36.0, 4), 1000.0);
        assert_eq!(hero_layout(1000.0, 1), (1000.0, 0.0));
        let (w, gap) = hero_layout(1000.0, 4);
        assert_eq!(gap, 14.0);
        assert_eq!(w, 826.0);
        assert_eq!(hero_scroll_x(0, 3, 1000.0), 0.0);
        let step = w + gap;
        let last_x = 3.0 * step - hero_scroll_x(3, 3, 1000.0);
        assert!((last_x + w - 1000.0).abs() < 1e-3);
    }
}
