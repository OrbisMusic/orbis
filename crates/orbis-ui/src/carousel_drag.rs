//! Embla-style hold-and-drag for the home carousels (hero mix + shelf).
use crate::state::OrbisApp;
use gpui::Pixels;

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
        self.carousel_drag = Some(CarouselDrag { kind, start_x: f32::from(x), dx: 0.0 });
    }

    pub fn drag_carousel_to(&mut self, x: Pixels, zoom: f32) {
        if let Some(d) = self.carousel_drag.as_mut() {
            d.dx = (f32::from(x) - d.start_x) / zoom.max(0.01);
        }
    }

    /// Ends the drag and snaps to the slide it was released on. Returns true if it had moved.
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
                if next != cur {
                    self.session.feature_index = next;
                    self.persist();
                }
            }
            CarouselKind::Shelf => {
                let cols = self.layout.shelf_cols().max(1);
                let max_offset =
                    usize::try_from(self.pages.shelf.total().unwrap_or(0)).unwrap_or(usize::MAX).div_ceil(crate::shelf::SHELF_ROWS).saturating_sub(cols);
                // Measured by the shelf; falls back to the main content width before the first paint.
                let card_w = if self.shelf_step_px > 0.0 { self.shelf_step_px } else { self.layout.content_w / cols as f32 };
                let cur = self.shelf_offset.min(max_offset);
                self.shelf_offset = cur.saturating_add_signed(release_steps(d.dx, card_w, card_w * 0.25)).min(max_offset);
            }
        }
        true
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
