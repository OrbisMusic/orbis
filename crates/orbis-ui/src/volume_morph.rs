//! Titlebar volume: a round button that springs open into a slider pill on hover,
//! and briefly "peeks" open with a glow when the volume changes from elsewhere.
use crate::state::OrbisApp;
use gpui::{Pixels, px};
use std::time::{Duration, Instant};

mod render;
#[cfg(test)]
mod tests;

pub use render::render_volume_morph;

pub(super) const BTN: f32 = 28.0;
pub(super) const EXTRA_W: f32 = 132.0;
const PEEK: Duration = Duration::from_millis(1400);
const LEAVE_GRACE: Duration = Duration::from_millis(280);
const FLASH_SECS: f32 = 0.7;
/// Keeps the pill open briefly after a wheel step so it can't collapse under the pointer mid-scroll.

#[derive(Default, Clone, Copy)]
pub(super) struct Spring {
    pub(super) x: f32,
    v: f32,
}

impl Spring {
    /// Semi-implicit Euler in fixed substeps; returns true while still moving.
    fn step(&mut self, target: f32, dt: f32, stiffness: f32, damping: f32) -> bool {
        let n = (dt / 0.004).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += (stiffness * (target - self.x) - damping * self.v) * h;
            self.x += self.v * h;
        }
        let moving = (target - self.x).abs() > 1e-3 || self.v.abs() > 1e-3;
        if !moving {
            *self = Spring { x: target, v: 0.0 };
        }
        moving
    }
}

pub struct VolumeMorph {
    pub(super) open: Spring,
    pub(super) vol: Spring,
    pub hovered: bool,
    pub dragging: bool,
    pub(super) left_at: Option<Instant>,
    peek_until: Option<Instant>,
    flash_at: Option<Instant>,
    last_target: Option<u8>,
    last_step: Instant,
}

impl Default for VolumeMorph {
    fn default() -> Self {
        Self {
            open: Spring::default(),
            vol: Spring::default(),
            hovered: false,
            dragging: false,
            left_at: None,
            peek_until: None,
            flash_at: None,
            last_target: None,
            last_step: Instant::now(),
        }
    }
}

impl VolumeMorph {
    /// Advances the springs toward `target_vol` (0..=100); returns true while a frame is still needed.
    pub fn step(&mut self, target_vol: u8) -> bool {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_step).as_secs_f32().min(0.05);
        self.last_step = now;
        match self.last_target {
            None => self.vol.x = f32::from(target_vol) / 100.0,
            Some(prev) if prev != target_vol && !self.hovered && !self.dragging => {
                // Changed from outside (keyboard, remote, media keys): peek open + flash.
                self.peek_until = Some(now + PEEK);
                self.flash_at = Some(now);
            }
            _ => {}
        }
        self.last_target = Some(target_vol);
        if self.peek_until.is_some_and(|t| now >= t) {
            self.peek_until = None;
        }
        if self.left_at.is_some_and(|t| now.duration_since(t) >= LEAVE_GRACE) {
            self.left_at = None;
        }
        if self.flash_at.is_some_and(|t| now.duration_since(t).as_secs_f32() >= FLASH_SECS) {
            self.flash_at = None;
        }

        let want_open = self.hovered || self.dragging || self.peek_until.is_some() || self.left_at.is_some();
        let target = f32::from(target_vol) / 100.0;
        // Slightly under-damped open spring gives the elastic "morph" overshoot.
        let a = self.open.step(if want_open { 1.0 } else { 0.0 }, dt, 260.0, 21.0);
        let b = if self.dragging {
            self.vol = Spring { x: target, v: 0.0 };
            false
        } else {
            self.vol.step(target, dt, 320.0, 34.0)
        };
        a || b || self.peek_until.is_some() || self.left_at.is_some() || self.flash_at.is_some()
    }

    pub(super) fn flash(&self) -> f32 {
        self.flash_at.map_or(0.0, |t| (1.0 - t.elapsed().as_secs_f32() / FLASH_SECS).clamp(0.0, 1.0).powi(2))
    }
}

impl OrbisApp {
    pub(super) fn set_volume_at_x(&mut self, x: Pixels) {
        if let Some(b) = self.vol_bounds
            && b.size.width > px(0.0)
        {
            let ratio = (x - b.origin.x) / b.size.width;
            if ratio.is_finite() {
                let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u8;
                if pct != self.session.volume || self.session.muted {
                    self.set_volume(pct);
                }
            }
        }
    }

    pub(crate) fn drag_volume_at(&mut self, x: Pixels) {
        self.set_volume_at_x(x);
    }
}
