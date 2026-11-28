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

const SCREEN_EDGE_PAD: f64 = 12.0;
const MINI_MIN_W: f64 = 320.0;
const MINI_MIN_H: f64 = 88.0;
const MINI_MAX_W: f64 = 500.0;
const MINI_MAX_H: f64 = 112.0;
const FULL_MIN_W: f64 = 760.0;
const FULL_MIN_H: f64 = 520.0;
const FULL_MAX_DIM: f64 = 10_000.0;

/// Computes a top-left-anchored frame in AppKit bottom-left screen coordinates,
/// clamped so the window never slides off the visible desktop.
pub fn anchor_top_left_frame(
    current: WindowFrame,
    target_w: f64,
    target_h: f64,
    screen: WindowFrame,
) -> WindowFrame {
    let top_y = current.y + current.h;
    let min_x = screen.x + SCREEN_EDGE_PAD;
    let max_x = (screen.x + screen.w - target_w - SCREEN_EDGE_PAD).max(min_x);
    let min_y = screen.y + SCREEN_EDGE_PAD;
    let max_y = (screen.y + screen.h - target_h - SCREEN_EDGE_PAD).max(min_y);
    WindowFrame {
        x: current.x.clamp(min_x, max_x),
        y: (top_y - target_h).clamp(min_y, max_y),
        w: target_w,
        h: target_h,
    }
}

/// Window min/max size limits for a mini window of `w x h` (custom mod sizes widen the range).
pub fn mini_size_limits(w: f64, h: f64) -> ((f64, f64), (f64, f64)) {
    (
        (MINI_MIN_W.min(w), MINI_MIN_H.min(h)),
        (MINI_MAX_W.max(w), MINI_MAX_H.max(h)),
    )
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos;

#[cfg(not(target_os = "macos"))]
mod macos {
    use super::SavedWindowState;
    pub fn enter_mini_window(_w: f32, _h: f32, _sticky: bool) -> Option<SavedWindowState> {
        None
    }
    pub fn set_window_sticky(_sticky: bool, _saved_behavior: Option<u64>) {}
    pub fn exit_mini_window(_saved: Option<SavedWindowState>) {}
    pub fn resize_mini_window(_w: f32, _h: f32) {}
    pub fn set_traffic_lights_visible(_visible: bool) {}
}

pub use macos::{
    enter_mini_window, exit_mini_window, resize_mini_window, set_traffic_lights_visible,
    set_window_sticky,
};

#[cfg(test)]
mod tests;
