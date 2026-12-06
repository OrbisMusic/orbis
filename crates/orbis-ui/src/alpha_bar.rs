mod context;
pub mod view;

pub use context::track_sort_text;
pub(crate) use context::{alpha_flash_bg, flash_cell};

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const ALPHA_PEEK_MS: u64 = 1200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlphaFlash {
    pub scroll_key: u64,
    pub item_idx: u64,
    pub strength: f32,
}

#[derive(Debug, Default)]
pub struct AlphaBarState {
    pub visible_until: Option<Instant>,
    pub opacity: f32,
    pub hover_zoom: f32,
    pub hovering: bool,
    pub hover_pos: Option<f32>,
    pub anim_focus: Option<f32>,
    pub step_at: Option<Instant>,
    pub flash: Option<AlphaFlash>,
    pub bar_bounds: Rc<Cell<(f32, f32)>>,
    pub scroll_track: Rc<Cell<Option<(u64, f32)>>>,
    pub pinned_bucket: Cell<Option<(u64, f32, usize)>>,
}

impl AlphaBarState {
    pub fn visible(&self) -> bool {
        self.opacity > 0.01 || self.hover_zoom > 0.01 || self.hovering || self.visible_until.is_some()
    }

    pub fn reset_hidden(&mut self) {
        self.visible_until = None;
        self.opacity = 0.0;
        self.hover_zoom = 0.0;
        self.hovering = false;
        self.hover_pos = None;
        self.anim_focus = None;
        self.step_at = None;
        self.flash = None;
        self.pinned_bucket.set(None);
    }

    pub fn trigger_flash(&mut self, scroll_key: u64, item_idx: u64) {
        self.flash = Some(AlphaFlash { scroll_key, item_idx, strength: 1.0 });
    }

    pub fn pin_bucket(&mut self, scroll_key: u64, scroll_y: f32, bucket: usize) {
        self.pinned_bucket.set(Some((scroll_key, scroll_y, bucket)));
    }

    pub fn active_pinned(&self, scroll_key: u64, scroll_y: f32) -> Option<usize> {
        let (k, py, b) = self.pinned_bucket.get()?;
        if k == scroll_key && (py - scroll_y).abs() <= 2.0 {
            Some(b)
        } else {
            self.pinned_bucket.set(None);
            None
        }
    }

    pub fn bump_peek(&mut self, now: Instant) {
        self.visible_until = Some(now + Duration::from_millis(ALPHA_PEEK_MS));
    }

    pub fn step(&mut self, hover_focus: Option<f32>, now: Instant) -> bool {
        let peeking = self.visible_until.is_some_and(|u| now < u);
        if !peeking {
            self.visible_until = None;
        }
        let target_alpha = if self.hovering || peeking { 1.0 } else { 0.0 };
        let target_zoom = if self.hovering { 1.0 } else { 0.0 };
        let dt = self.step_at.map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32()).min(1.0 / 30.0);

        let da = target_alpha - self.opacity;
        let fading = da.abs() >= 0.01;
        if fading {
            let speed = if target_alpha > self.opacity { 18.0 } else { 8.0 };
            self.opacity += da * (1.0 - (-speed * dt).exp());
        } else {
            self.opacity = target_alpha;
        }

        let dz = target_zoom - self.hover_zoom;
        let zoom_moving = dz.abs() >= 0.01;
        if zoom_moving {
            let speed = if target_zoom > self.hover_zoom { 20.0 } else { 14.0 };
            self.hover_zoom += dz * (1.0 - (-speed * dt).exp());
        } else {
            self.hover_zoom = target_zoom;
        }

        let mut flash_moving = false;
        if let Some(mut f) = self.flash {
            f.strength = (f.strength - dt * 0.85).max(0.0);
            if f.strength <= 0.01 {
                self.flash = None;
            } else {
                self.flash = Some(f);
                flash_moving = true;
            }
        }

        if self.opacity == 0.0 && target_alpha == 0.0 && self.hover_zoom == 0.0 && !flash_moving {
            self.anim_focus = None;
            self.step_at = None;
            return false;
        }

        let mut focus_moving = false;
        if let Some(target) = hover_focus {
            match self.anim_focus {
                None => self.anim_focus = Some(target),
                Some(cur) if (target - cur).abs() >= 0.01 => {
                    self.anim_focus = Some(cur + (target - cur) * (1.0 - (-22.0 * dt).exp()));
                    focus_moving = true;
                }
                Some(_) => self.anim_focus = Some(target),
            }
        } else if self.hover_zoom == 0.0 {
            self.anim_focus = None;
        }
        let moving = fading || zoom_moving || focus_moving || flash_moving;
        self.step_at = if moving { Some(now) } else { None };
        moving
    }
}

/// Raised-cosine Dock magnification weight in `0.0..=1.0` over a 3-letter radius.
pub fn dock_weight(dist: f32) -> f32 {
    let d = dist.abs();
    if d >= 3.0 {
        return 0.0;
    }
    (0.5 * (1.0 + (d / 3.0 * std::f32::consts::PI).cos())).powf(1.3)
}

/// Returns the bucket at `slot` if populated, otherwise the nearest populated bucket in visual order (preferring downward on ties).
pub fn nearest_populated_slot(slot: usize, asc: bool, offsets: &[Option<u64>; 27]) -> Option<usize> {
    let slot = slot.min(26);
    let b0 = orbis_types::alpha::bucket_at_slot(slot, asc);
    if offsets[b0].is_some() {
        return Some(b0);
    }
    for d in 1..27 {
        if slot + d < 27 {
            let b = orbis_types::alpha::bucket_at_slot(slot + d, asc);
            if offsets[b].is_some() {
                return Some(b);
            }
        }
        if let Some(prev) = slot.checked_sub(d) {
            let b = orbis_types::alpha::bucket_at_slot(prev, asc);
            if offsets[b].is_some() {
                return Some(b);
            }
        }
    }
    None
}

/// Returns `b` if populated, otherwise the nearest populated bucket in ascending order.
pub fn nearest_populated_bucket(b: usize, offsets: &[Option<u64>; 27]) -> Option<usize> {
    nearest_populated_slot(b, true, offsets)
}

/// Resolves the active bucket from the top-left visible item, falling back to `offsets` while paging.
pub fn active_alpha_bucket(first_idx: u64, item_bucket: Option<usize>, offsets: &[Option<u64>; 27]) -> Option<usize> {
    if let Some(b) = item_bucket {
        return Some(b);
    }
    let mut best: Option<(u64, usize)> = None;
    let mut earliest: Option<(u64, usize)> = None;
    for (b, off) in offsets.iter().enumerate() {
        let Some(off) = *off else { continue };
        if earliest.is_none_or(|(eo, _)| off < eo) {
            earliest = Some((off, b));
        }
        if off <= first_idx && best.is_none_or(|(bo, _)| off >= bo) {
            best = Some((off, b));
        }
    }
    best.or(earliest).map(|(_, b)| b)
}

/// Computes the negative GPUI `ScrollHandle` y-offset for jumping to `item_idx`.
pub fn jump_scroll_y(item_idx: u64, cols: usize, row_h: f32, header_h: f32, max_offset_h: f32) -> f32 {
    let cols = cols.max(1);
    let target_row = (item_idx as usize) / cols;
    if target_row == 0 {
        return 0.0;
    }
    let y = (header_h + target_row as f32 * row_h - 12.0).clamp(0.0, max_offset_h.max(0.0));
    if y == 0.0 { 0.0 } else { -y }
}
