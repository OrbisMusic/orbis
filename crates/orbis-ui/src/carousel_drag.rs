//! Embla-style hold-and-drag for the home carousels (hero mix + shelf).
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use gpui::{Context, Pixels};
use orbis_deck::NativeSlot;
use std::time::{Duration, Instant};

/// Below this many logical px a press is still a click, not a drag.
const CLICK_SLOP: f32 = 6.0;
/// A hero swipe past this many logical px flips to the neighbour mix.
const HERO_FLIP_PX: f32 = 60.0;
/// How long the hero rests on a slide before it moves on by itself.
const HERO_DWELL: Duration = Duration::from_secs(4);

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
                let from_px = clamped + (next as isize - cur as isize) as f32 * self.layout.bleed_w();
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
        let from_px = (next as isize - cur as isize) as f32 * self.layout.bleed_w();
        self.session.feature_index = next;
        self.persist();
        self.push_settle(CarouselKind::Hero, from_px, cur);
    }

    /// Flips the hero forward once its slide has rested for `HERO_DWELL`; returns how long until the next look. The
    /// rest starts over while the hero is hovered, dragged, covered or out of view, or it may not move by itself.
    pub(crate) fn auto_advance_hero(&mut self, now: Instant, may_move: bool, cx: &mut Context<'_, Self>) -> Duration {
        let n = self.hero_mix_indices().len();
        if n < 2 || !may_move || self.hero_hovered || self.carousel_drag.is_some() || !self.hero_in_view() {
            self.hero_shown_at = now;
            return HERO_DWELL;
        }
        let left = HERO_DWELL.saturating_sub(now.saturating_duration_since(self.hero_shown_at));
        if !left.is_zero() {
            return left;
        }
        let cur = self.session.feature_index.min(n - 1);
        // Not persisted here: a disk write every few seconds for nothing the user did.
        self.session.feature_index = (cur + 1) % n;
        self.push_settle(CarouselKind::Hero, self.layout.bleed_w(), cur);
        self.invalidate_each([Dirty::Local(ViewKey::Slot(NativeSlot::Hero)), Dirty::Local(ViewKey::Slot(NativeSlot::Home))], cx);
        HERO_DWELL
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
            CarouselKind::Hero => {
                self.hero_settle = s;
                self.hero_shown_at = Instant::now();
            }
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
}
