use super::{
    FULL_MAX_DIM, FULL_MIN_H, FULL_MIN_W, SavedWindowState, WindowFrame, anchor_top_left_frame,
    mini_size_limits,
};
use cocoa::appkit::{
    NSApp, NSScreen, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use cocoa::base::{BOOL, NO, YES, id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSInteger, NSPoint, NSRect, NSSize};
use objc::{msg_send, sel, sel_impl};
use std::ffi::c_void;
use std::ptr::addr_of;

const NS_NORMAL_WINDOW_LEVEL: NSInteger = 0;
const NS_FLOATING_WINDOW_LEVEL: NSInteger = 3;

#[repr(C)]
struct DispatchQueue {
    _private: [u8; 0],
}

unsafe extern "C" {
    static _dispatch_main_q: DispatchQueue;
    fn dispatch_async_f(
        queue: *const DispatchQueue,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

extern "C" fn run_deferred(ctx: *mut c_void) {
    let work = unsafe { Box::from_raw(ctx as *mut Box<dyn FnOnce()>) };
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        work();
        let _: () = msg_send![pool, drain];
    }
}

/// Defers NSWindow mutations to the next main RunLoop turn so GPUI releases
/// its mutable borrows before AppKit synchronously fires `setFrameSize:` / `on_resize`.
fn defer_on_main_queue(f: impl FnOnce() + 'static) {
    let boxed: Box<Box<dyn FnOnce()>> = Box::new(Box::new(f));
    unsafe {
        dispatch_async_f(
            addr_of!(_dispatch_main_q),
            Box::into_raw(boxed) as *mut c_void,
            run_deferred,
        );
    }
}

fn from_ns_rect(r: NSRect) -> WindowFrame {
    WindowFrame {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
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
        return WindowFrame {
            x: 0.0,
            y: 0.0,
            w: 1440.0,
            h: 900.0,
        };
    }
    from_ns_rect(unsafe { NSScreen::visibleFrame(screen) })
}

unsafe fn set_zoom_enabled(win: id, enabled: bool) {
    let btn: id =
        unsafe { msg_send![win, standardWindowButton: NSWindowButton::NSWindowZoomButton] };
    if btn != nil {
        let flag: BOOL = if enabled { YES } else { NO };
        let _: () = unsafe { msg_send![btn, setEnabled: flag] };
    }
}

unsafe fn apply_sticky_level(win: id, sticky: bool, restored_behavior: u64) {
    if sticky {
        let sticky_bits: u64 =
            (NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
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
        let pool = NSAutoreleasePool::new(nil);
        let st = active_window().map(|win| {
            let raw_behavior: u64 = msg_send![win, collectionBehavior];
            SavedWindowState {
                frame: from_ns_rect(NSWindow::frame(win)),
                collection_behavior: raw_behavior,
            }
        });
        let _: () = msg_send![pool, drain];
        st
    };
    let orig_behavior = saved.map(|s| s.collection_behavior).unwrap_or(0);
    defer_on_main_queue(move || unsafe {
        let Some(win) = active_window() else { return };
        let style_mask: NSWindowStyleMask = msg_send![win, styleMask];
        if style_mask.contains(NSWindowStyleMask::NSFullScreenWindowMask) {
            let _: () = msg_send![win, toggleFullScreen: nil];
        }
        apply_mini_frame(win, target_w, target_h);
        set_zoom_enabled(win, false);
        apply_sticky_level(win, sticky, orig_behavior);
    });
    saved
}

unsafe fn apply_mini_frame(win: id, target_w: f32, target_h: f32) {
    let (w, h) = (f64::from(target_w), f64::from(target_h));
    let ((min_w, min_h), (max_w, max_h)) = mini_size_limits(w, h);
    let cur_frame = from_ns_rect(unsafe { NSWindow::frame(win) });
    let next = anchor_top_left_frame(cur_frame, w, h, unsafe { visible_screen_frame(win) });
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

/// Shows or hides the three standard macOS window buttons (`titlebar: "none"`).
pub fn set_traffic_lights_visible(visible: bool) {
    defer_on_main_queue(move || unsafe {
        let Some(win) = active_window() else { return };
        let hidden: BOOL = if visible { NO } else { YES };
        for kind in [
            NSWindowButton::NSWindowCloseButton,
            NSWindowButton::NSWindowMiniaturizeButton,
            NSWindowButton::NSWindowZoomButton,
        ] {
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
        let restored_behavior = saved.map(|s| s.collection_behavior).unwrap_or(0);
        apply_sticky_level(win, false, restored_behavior);
        set_zoom_enabled(win, true);
        win.setMinSize_(NSSize::new(FULL_MIN_W, FULL_MIN_H));
        win.setMaxSize_(NSSize::new(FULL_MAX_DIM, FULL_MAX_DIM));
        if let Some(prev) = saved {
            win.setFrame_display_animate_(to_ns_rect(prev.frame), YES, YES);
        }
    });
}
