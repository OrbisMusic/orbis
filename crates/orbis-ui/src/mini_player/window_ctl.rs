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
const MINI_MIN_W: f64 = 324.0;
const MINI_MIN_H: f64 = 128.0;
const MINI_MAX_W: f64 = 440.0;
const MINI_MAX_H: f64 = 760.0;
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
    let raw_x = current.x;
    let raw_y = top_y - target_h;

    let min_x = screen.x + SCREEN_EDGE_PAD;
    let max_x = (screen.x + screen.w - target_w - SCREEN_EDGE_PAD).max(min_x);
    let min_y = screen.y + SCREEN_EDGE_PAD;
    let max_y = (screen.y + screen.h - target_h - SCREEN_EDGE_PAD).max(min_y);

    WindowFrame {
        x: raw_x.clamp(min_x, max_x),
        y: raw_y.clamp(min_y, max_y),
        w: target_w,
        h: target_h,
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos {
    use super::{
        FULL_MAX_DIM, FULL_MIN_H, FULL_MIN_W, MINI_MAX_H, MINI_MAX_W, MINI_MIN_H, MINI_MIN_W,
        SavedWindowState, WindowFrame, anchor_top_left_frame,
    };
    use cocoa::appkit::{
        NSApp, NSScreen, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use cocoa::base::{BOOL, NO, YES, id, nil};
    use cocoa::foundation::{NSAutoreleasePool, NSInteger, NSPoint, NSRect, NSSize};
    use objc::{msg_send, sel, sel_impl};

    const NS_NORMAL_WINDOW_LEVEL: NSInteger = 0;
    const NS_FLOATING_WINDOW_LEVEL: NSInteger = 3;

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
        let key: id = unsafe { msg_send![app, keyWindow] };
        if key != nil {
            return Some(key);
        }
        let main: id = unsafe { msg_send![app, mainWindow] };
        if main != nil {
            return Some(main);
        }
        let list: id = unsafe { msg_send![app, windows] };
        if list == nil {
            return None;
        }
        let count: usize = unsafe { msg_send![list, count] };
        if count == 0 {
            return None;
        }
        let first: id = unsafe { msg_send![list, objectAtIndex: 0usize] };
        if first != nil { Some(first) } else { None }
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
            unsafe {
                win.setLevel_(NS_FLOATING_WINDOW_LEVEL);
                win.setCollectionBehavior_(
                    NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
                        | NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary,
                );
            }
        } else {
            let behavior = NSWindowCollectionBehavior::from_bits_truncate(restored_behavior);
            unsafe {
                win.setLevel_(NS_NORMAL_WINDOW_LEVEL);
                win.setCollectionBehavior_(behavior);
            }
        }
    }

    pub fn enter_mini_window(target_w: f32, target_h: f32, sticky: bool) -> Option<SavedWindowState> {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let saved = active_window().map(|win| {
                let style_mask: NSWindowStyleMask = msg_send![win, styleMask];
                if style_mask.contains(NSWindowStyleMask::NSFullScreenWindowMask) {
                    let _: () = msg_send![win, toggleFullScreen: nil];
                }
                let cur_frame = from_ns_rect(win.frame());
                let orig_behavior = win.collectionBehavior().bits();
                let screen = visible_screen_frame(win);
                let next = anchor_top_left_frame(cur_frame, f64::from(target_w), f64::from(target_h), screen);

                win.setMinSize_(NSSize::new(MINI_MIN_W, MINI_MIN_H));
                win.setMaxSize_(NSSize::new(MINI_MAX_W, MINI_MAX_H));
                set_zoom_enabled(win, false);
                win.setFrame_display_animate_(to_ns_rect(next), YES, YES);
                apply_sticky_level(win, sticky, orig_behavior);

                SavedWindowState { frame: cur_frame, collection_behavior: orig_behavior }
            });
            let _: () = msg_send![pool, drain];
            saved
        }
    }

    pub fn resize_mini_window(target_w: f32, target_h: f32) {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            if let Some(win) = active_window() {
                let cur_frame = from_ns_rect(win.frame());
                let screen = visible_screen_frame(win);
                let next = anchor_top_left_frame(cur_frame, f64::from(target_w), f64::from(target_h), screen);
                win.setFrame_display_animate_(to_ns_rect(next), YES, YES);
            }
            let _: () = msg_send![pool, drain];
        }
    }

    pub fn set_window_sticky(sticky: bool, saved_behavior: Option<u64>) {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            if let Some(win) = active_window() {
                apply_sticky_level(win, sticky, saved_behavior.unwrap_or(0));
            }
            let _: () = msg_send![pool, drain];
        }
    }

    pub fn exit_mini_window(saved: Option<SavedWindowState>) {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            if let Some(win) = active_window() {
                let restored_behavior = saved.map(|s| s.collection_behavior).unwrap_or(0);
                apply_sticky_level(win, false, restored_behavior);
                set_zoom_enabled(win, true);
                win.setMinSize_(NSSize::new(FULL_MIN_W, FULL_MIN_H));
                win.setMaxSize_(NSSize::new(FULL_MAX_DIM, FULL_MAX_DIM));
                if let Some(prev) = saved {
                    win.setFrame_display_animate_(to_ns_rect(prev.frame), YES, YES);
                }
            }
            let _: () = msg_send![pool, drain];
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod macos {
    use super::SavedWindowState;
    pub fn enter_mini_window(_w: f32, _h: f32, _sticky: bool) -> Option<SavedWindowState> { None }
    pub fn resize_mini_window(_w: f32, _h: f32) {}
    pub fn set_window_sticky(_sticky: bool, _saved_behavior: Option<u64>) {}
    pub fn exit_mini_window(_saved: Option<SavedWindowState>) {}
}

pub use macos::{enter_mini_window, exit_mini_window, resize_mini_window, set_window_sticky};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_top_left_and_clamps_to_screen_bounds() {
        let screen = WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
        let full = WindowFrame { x: 40.0, y: 20.0, w: 1360.0, h: 860.0 };
        let mini = anchor_top_left_frame(full, 336.0, 500.0, screen);
        assert_eq!(mini.x, 40.0);
        assert_eq!(mini.y, 380.0);
        assert_eq!(mini.y + mini.h, full.y + full.h);

        let off_bottom = WindowFrame { x: 1300.0, y: 100.0, w: 336.0, h: 136.0 };
        let clamped = anchor_top_left_frame(off_bottom, 336.0, 500.0, screen);
        assert_eq!(clamped.x, 1440.0 - 336.0 - SCREEN_EDGE_PAD);
        assert_eq!(clamped.y, SCREEN_EDGE_PAD);
    }
}
