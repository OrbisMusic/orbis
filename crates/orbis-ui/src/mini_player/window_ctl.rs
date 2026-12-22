#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowFrame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedWindowState {
    pub frame: WindowFrame,
    pub collection_behavior: u64,
}

/// What stays in place sideways when a small player's window changes its size; its top edge always does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Left,
    Middle,
    /// The left edge goes to this place on the screen.
    At(f64),
}

impl Anchor {
    /// The left edge for a window `w` wide, before it is kept on the screen.
    fn left(self, cur: WindowFrame, w: f64) -> f64 {
        match self {
            Self::Left => cur.x,
            Self::Middle => cur.x + (cur.w - w) / 2.0,
            Self::At(x) => x,
        }
    }
}

const SCREEN_EDGE_PAD: f64 = 12.0;
const MINI_MIN_W: f64 = 320.0;
const MINI_MIN_H: f64 = 88.0;
const MINI_MAX_W: f64 = 500.0;
const MINI_MAX_H: f64 = 112.0;
const FULL_MIN_W: f64 = 760.0;
const FULL_MIN_H: f64 = 520.0;
const FULL_MAX_DIM: f64 = 10_000.0;

/// Window min/max size limits for a mini window of `w x h` (custom mod sizes widen the range).
pub fn mini_size_limits(w: f64, h: f64) -> ((f64, f64), (f64, f64)) {
    ((MINI_MIN_W.min(w), MINI_MIN_H.min(h)), (MINI_MAX_W.max(w), MINI_MAX_H.max(h)))
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

/// Computes a top-left-anchored frame in AppKit bottom-left screen coordinates,
/// clamped so the window never slides off the visible desktop.
pub fn anchor_top_left_frame(current: WindowFrame, target_w: f64, target_h: f64, screen: WindowFrame) -> WindowFrame {
    let tw = finite_or(target_w, MINI_MIN_W).clamp(240.0, FULL_MAX_DIM);
    let th = finite_or(target_h, MINI_MIN_H).clamp(MINI_MIN_H, FULL_MAX_DIM);
    let (sx, sy) = (finite_or(screen.x, 0.0), finite_or(screen.y, 0.0));
    let sw = finite_or(screen.w, 1440.0).max(tw + SCREEN_EDGE_PAD * 2.0);
    let sh = finite_or(screen.h, 900.0).max(th + SCREEN_EDGE_PAD * 2.0);
    let cx = finite_or(current.x, sx + SCREEN_EDGE_PAD);
    let cy = finite_or(current.y, sy + SCREEN_EDGE_PAD);
    let top_y = cy + finite_or(current.h, th);
    let min_x = sx + SCREEN_EDGE_PAD;
    let max_x = (sx + sw - tw - SCREEN_EDGE_PAD).max(min_x);
    let min_y = sy + SCREEN_EDGE_PAD;
    let max_y = (sy + sh - th - SCREEN_EDGE_PAD).max(min_y);
    WindowFrame { x: cx.clamp(min_x, max_x), y: (top_y - th).clamp(min_y, max_y), w: tw, h: th }
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos;

#[cfg(not(target_os = "macos"))]
mod fallback;

#[cfg(not(target_os = "macos"))]
pub use fallback::{enter_mini_window, exit_mini_window, resize_main_window, set_traffic_lights_visible, set_window_sticky};
#[cfg(target_os = "macos")]
pub use macos::{enter_mini_window, exit_mini_window, resize_main_window, set_traffic_lights_visible, set_window_sticky};

#[cfg(test)]
#[path = "window_ctl_tests.rs"]
mod tests;
