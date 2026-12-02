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
    let tw = finite_or(target_w, MINI_MIN_W).clamp(MINI_MIN_W, FULL_MAX_DIM);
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
mod macos {
    use super::*;
    use cocoa::appkit::{NSApp, NSScreen, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask};
    use cocoa::base::{BOOL, NO, YES, id, nil};
    use cocoa::foundation::{NSAutoreleasePool, NSInteger, NSPoint, NSRect, NSSize};
    use objc::{class, msg_send, sel, sel_impl};
    use std::ffi::c_void;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr::addr_of;

    struct PoolGuard(id);
    impl PoolGuard {
        unsafe fn new() -> Self {
            Self(unsafe { NSAutoreleasePool::new(nil) })
        }
    }
    impl Drop for PoolGuard {
        fn drop(&mut self) {
            if self.0 != nil {
                unsafe {
                    let _: () = msg_send![self.0, drain];
                }
            }
        }
    }

    unsafe fn is_main_thread() -> bool {
        let is_main: BOOL = unsafe { msg_send![class!(NSThread), isMainThread] };
        is_main != NO
    }

    const NS_NORMAL_WINDOW_LEVEL: NSInteger = 0;
    const NS_FLOATING_WINDOW_LEVEL: NSInteger = 3;

    #[repr(C)]
    struct DispatchQueue {
        _private: [u8; 0],
    }

    unsafe extern "C" {
        static _dispatch_main_q: DispatchQueue;
        fn dispatch_async_f(queue: *const DispatchQueue, context: *mut c_void, work: extern "C" fn(*mut c_void));
    }

    extern "C" fn run_deferred(ctx: *mut c_void) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let work = unsafe { Box::from_raw(ctx as *mut Box<dyn FnOnce() + Send>) };
            let _pool = unsafe { PoolGuard::new() };
            work();
        }));
    }

    fn defer_on_main_queue(f: impl FnOnce() + Send + 'static) {
        let boxed: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
        unsafe {
            dispatch_async_f(addr_of!(_dispatch_main_q), Box::into_raw(boxed) as *mut c_void, run_deferred);
        }
    }

    fn from_ns_rect(r: NSRect) -> WindowFrame {
        WindowFrame { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height }
    }
    fn to_ns_rect(f: WindowFrame) -> NSRect {
        NSRect::new(NSPoint::new(f.x, f.y), NSSize::new(f.w, f.h))
    }

    unsafe fn active_window() -> Option<id> {
        let app = unsafe { NSApp() };
        if app == nil {
            return None;
        }
        let is_main_candidate = |w: id| -> bool {
            if w == nil {
                return false;
            }
            let can_main: BOOL = unsafe { msg_send![w, canBecomeMainWindow] };
            can_main != NO
        };
        let main: id = unsafe { msg_send![app, mainWindow] };
        if is_main_candidate(main) {
            return Some(main);
        }
        let key: id = unsafe { msg_send![app, keyWindow] };
        if is_main_candidate(key) {
            return Some(key);
        }
        let list: id = unsafe { msg_send![app, windows] };
        if list == nil {
            return None;
        }
        let count: usize = unsafe { msg_send![list, count] };
        for i in 0..count {
            let win: id = unsafe { msg_send![list, objectAtIndex: i] };
            if is_main_candidate(win) {
                return Some(win);
            }
        }
        None
    }

    unsafe fn visible_screen_frame(win: id) -> WindowFrame {
        let mut screen: id = unsafe { win.screen() };
        if screen == nil {
            screen = unsafe { NSScreen::mainScreen(nil) };
        }
        if screen == nil {
            return WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
        }
        from_ns_rect(unsafe { NSScreen::visibleFrame(screen) })
    }

    unsafe fn set_zoom_enabled(win: id, enabled: bool) {
        let btn: id = unsafe { msg_send![win, standardWindowButton: NSWindowButton::NSWindowZoomButton] };
        if btn != nil {
            let flag: BOOL = if enabled { YES } else { NO };
            let _: () = unsafe { msg_send![btn, setEnabled: flag] };
        }
    }

    unsafe fn apply_sticky_level(win: id, sticky: bool, restored_behavior: u64) {
        if sticky {
            let sticky_bits: u64 = (NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
                | NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary)
                .bits();
            unsafe {
                win.setLevel_(NS_FLOATING_WINDOW_LEVEL);
                let _: () = msg_send![win, setCollectionBehavior: sticky_bits];
            }
        } else {
            unsafe {
                win.setLevel_(NS_NORMAL_WINDOW_LEVEL);
                let _: () = msg_send![win, setCollectionBehavior: restored_behavior];
            }
        }
    }

    pub fn enter_mini_window(target_w: f32, target_h: f32, sticky: bool) -> Option<SavedWindowState> {
        let saved = unsafe {
            if !is_main_thread() {
                return None;
            }
            let _pool = PoolGuard::new();
            active_window().map(|win| SavedWindowState { frame: from_ns_rect(NSWindow::frame(win)), collection_behavior: msg_send![win, collectionBehavior] })
        };
        let orig_behavior = saved.map(|s| s.collection_behavior).unwrap_or(0);
        defer_on_main_queue(move || unsafe {
            let Some(win) = active_window() else { return };
            let raw_mask: u64 = msg_send![win, styleMask];
            let style_mask = NSWindowStyleMask::from_bits_truncate(raw_mask);
            if style_mask.contains(NSWindowStyleMask::NSFullScreenWindowMask) {
                let _: () = msg_send![win, toggleFullScreen: nil];
            }
            set_zoom_enabled(win, false);
            apply_mini_frame(win, target_w, target_h);
            apply_sticky_level(win, sticky, orig_behavior);
        });
        saved
    }

    unsafe fn apply_mini_frame(win: id, target_w: f32, target_h: f32) {
        let (w, h) = (f64::from(target_w), f64::from(target_h));
        let ((min_w, min_h), (max_w, max_h)) = mini_size_limits(w, h);
        let next = anchor_top_left_frame(from_ns_rect(unsafe { NSWindow::frame(win) }), w, h, unsafe { visible_screen_frame(win) });
        unsafe {
            win.setMinSize_(NSSize::new(min_w, min_h));
            win.setMaxSize_(NSSize::new(max_w, max_h));
            win.setFrame_display_animate_(to_ns_rect(next), YES, YES);
        }
    }

    /// Resizes an active mini window in place (e.g. falling back from a mod to the native capsule).
    pub fn resize_mini_window(target_w: f32, target_h: f32) {
        defer_on_main_queue(move || unsafe {
            if let Some(win) = active_window() {
                apply_mini_frame(win, target_w, target_h);
            }
        });
    }

    /// Resizes the main window keeping its top-left corner; `target_h <= 0` keeps the height.
    pub fn resize_main_window(target_w: f32, target_h: f32) {
        defer_on_main_queue(move || unsafe {
            let Some(win) = active_window() else { return };
            let cur = from_ns_rect(NSWindow::frame(win));
            let h = if target_h > 0.0 { f64::from(target_h) } else { cur.h };
            let w = f64::from(target_w).clamp(240.0, FULL_MAX_DIM);
            win.setMinSize_(NSSize::new(w.min(FULL_MIN_W), h.min(FULL_MIN_H)));
            win.setFrame_display_animate_(to_ns_rect(anchor_top_left_frame(cur, w, h, visible_screen_frame(win))), YES, YES);
        });
    }

    /// Shows or hides the three standard macOS window buttons (`titlebar: "none"`).
    pub fn set_traffic_lights_visible(visible: bool) {
        defer_on_main_queue(move || unsafe {
            let Some(win) = active_window() else { return };
            let hidden: BOOL = if visible { NO } else { YES };
            for kind in [NSWindowButton::NSWindowCloseButton, NSWindowButton::NSWindowMiniaturizeButton, NSWindowButton::NSWindowZoomButton] {
                let btn: id = msg_send![win, standardWindowButton: kind];
                if btn != nil {
                    let _: () = msg_send![btn, setHidden: hidden];
                }
            }
        });
    }

    pub fn set_window_sticky(sticky: bool, saved_behavior: Option<u64>) {
        defer_on_main_queue(move || unsafe {
            if let Some(win) = active_window() {
                apply_sticky_level(win, sticky, saved_behavior.unwrap_or(0));
            }
        });
    }

    pub fn exit_mini_window(saved: Option<SavedWindowState>) {
        defer_on_main_queue(move || unsafe {
            let Some(win) = active_window() else { return };
            apply_sticky_level(win, false, saved.map(|s| s.collection_behavior).unwrap_or(0));
            set_zoom_enabled(win, true);
            win.setMinSize_(NSSize::new(FULL_MIN_W, FULL_MIN_H));
            win.setMaxSize_(NSSize::new(FULL_MAX_DIM, FULL_MAX_DIM));
            if let Some(prev) = saved {
                win.setFrame_display_animate_(to_ns_rect(prev.frame), YES, YES);
            }
        });
    }
}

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
    pub fn resize_main_window(_w: f32, _h: f32) {}
}

pub use macos::{enter_mini_window, exit_mini_window, resize_main_window, resize_mini_window, set_traffic_lights_visible, set_window_sticky};

#[cfg(test)]
#[path = "window_ctl_tests.rs"]
mod tests;
