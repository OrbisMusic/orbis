// Drives the main NSWindow through AppKit (objc) and libdispatch.
#![allow(unsafe_code)]
use super::*;
use crate::amp::appkit;
use cocoa::appkit::{NSApp, NSScreen, NSWindow, NSWindowButton, NSWindowCollectionBehavior, NSWindowStyleMask};
use cocoa::base::{BOOL, NO, YES, id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSInteger, NSPoint, NSRect, NSSize};
use objc::{class, msg_send, sel, sel_impl};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::addr_of;

struct PoolGuard(id);
impl PoolGuard {
    /// # Safety
    /// Main thread only; the guard must drop on the thread that made it.
    unsafe fn new() -> Self {
        // SAFETY: the caller is on the main thread, so the pool nests in its run loop.
        Self(unsafe { NSAutoreleasePool::new(nil) })
    }
}
impl Drop for PoolGuard {
    fn drop(&mut self) {
        if self.0 != nil {
            // SAFETY: `self.0` is the pool made in `new`, drained once on the same thread.
            unsafe {
                let _: () = msg_send![self.0, drain];
            }
        }
    }
}

unsafe fn is_main_thread() -> bool {
    // SAFETY: class message with no arguments, valid on any thread.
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
        // SAFETY: `ctx` is the `Box::into_raw` from `defer_on_main_queue`, handed to this callback exactly once.
        let work = unsafe { Box::from_raw(ctx as *mut Box<dyn FnOnce() + Send>) };
        // SAFETY: GCD runs this on the main queue, i.e. the main thread.
        let _pool = unsafe { PoolGuard::new() };
        work();
    }));
}

fn defer_on_main_queue(f: impl FnOnce() + Send + 'static) {
    let boxed: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    // SAFETY: the main queue is a static libdispatch object; ownership of `boxed` passes to `run_deferred`.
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
    // SAFETY: main thread (callers check or run on the main queue); every receiver is NSApp, its window list or a
    // window from it, nil-checked, and indices stay below `count`.
    unsafe {
        let app = NSApp();
        if app == nil {
            return None;
        }
        let is_main_candidate = |w: id| -> bool {
            if w == nil {
                return false;
            }
            let can_main: BOOL = msg_send![w, canBecomeMainWindow];
            // The Classic Amp skin's small windows can be main too, but have an empty mask (its library only loses the title).
            let mask: u64 = msg_send![w, styleMask];
            can_main != NO && mask & (NSWindowStyleMask::NSTitledWindowMask | NSWindowStyleMask::NSFullSizeContentViewWindowMask).bits() != 0
        };
        let main: id = msg_send![app, mainWindow];
        if is_main_candidate(main) {
            return Some(main);
        }
        let key: id = msg_send![app, keyWindow];
        if is_main_candidate(key) {
            return Some(key);
        }
        let list: id = msg_send![app, windows];
        if list == nil {
            return None;
        }
        let count: usize = msg_send![list, count];
        (0..count).map(|i| -> id { msg_send![list, objectAtIndex: i] }).find(|&win| is_main_candidate(win))
    }
}

unsafe fn visible_screen_frame(win: id) -> WindowFrame {
    // SAFETY: `win` is a live NSWindow (caller contract); screens are nil-checked before use.
    unsafe {
        let mut screen: id = win.screen();
        if screen == nil {
            screen = NSScreen::mainScreen(nil);
        }
        if screen == nil {
            return WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
        }
        from_ns_rect(NSScreen::visibleFrame(screen))
    }
}

unsafe fn set_zoom_enabled(win: id, enabled: bool) {
    // SAFETY: `win` is a live NSWindow (caller contract); the button is nil-checked.
    unsafe {
        let btn: id = msg_send![win, standardWindowButton: NSWindowButton::NSWindowZoomButton];
        if btn != nil {
            let _: () = msg_send![btn, setEnabled: if enabled { YES } else { NO }];
        }
    }
}

unsafe fn apply_sticky_level(win: id, sticky: bool, restored_behavior: u64) {
    let (level, behavior) = if sticky {
        let sticky_bits: u64 = (NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces
            | NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary)
            .bits();
        (NS_FLOATING_WINDOW_LEVEL, sticky_bits)
    } else {
        (NS_NORMAL_WINDOW_LEVEL, restored_behavior)
    };
    // SAFETY: `win` is a live NSWindow (caller contract), on the main thread.
    unsafe {
        win.setLevel_(level);
        let _: () = msg_send![win, setCollectionBehavior: behavior];
    }
}

/// `shaped` takes the window's frame and shadow away, for a player that is not a rectangle; `centred` keeps the window's middle in place, not its left edge.
pub fn enter_mini_window(target_w: f32, target_h: f32, sticky: bool, shaped: bool, centred: bool) -> Option<SavedWindowState> {
    // SAFETY: returns before any AppKit call off the main thread; the window comes from `active_window`.
    let saved = unsafe {
        if !is_main_thread() {
            return None;
        }
        let _pool = PoolGuard::new();
        active_window().map(|win| SavedWindowState { frame: from_ns_rect(NSWindow::frame(win)), collection_behavior: msg_send![win, collectionBehavior] })
    };
    let orig_behavior = saved.map(|s| s.collection_behavior).unwrap_or(0);
    // SAFETY: runs on the main queue; `active_window` yields a live NSWindow for the AppKit calls.
    defer_on_main_queue(move || unsafe {
        let Some(win) = active_window() else { return };
        let raw_mask: u64 = msg_send![win, styleMask];
        let style_mask = NSWindowStyleMask::from_bits_truncate(raw_mask);
        if style_mask.contains(NSWindowStyleMask::NSFullScreenWindowMask) {
            let _: () = msg_send![win, toggleFullScreen: nil];
        }
        set_framed(win, !shaped);
        set_zoom_enabled(win, false);
        apply_mini_frame(win, target_w, target_h, centred);
        apply_sticky_level(win, sticky, orig_behavior);
    });
    saved
}

unsafe fn set_framed(win: id, on: bool) {
    // SAFETY: `win` is a live NSWindow (caller contract), on the main thread.
    let (mask, number): (u64, isize) = unsafe { (msg_send![win, styleMask], msg_send![win, windowNumber]) };
    if (mask & NSWindowStyleMask::NSTitledWindowMask.bits() != 0) != on {
        appkit::framed(number, on);
        appkit::shadow(number, on);
    }
}

unsafe fn apply_mini_frame(win: id, target_w: f32, target_h: f32, centred: bool) {
    let (w, h) = (f64::from(target_w), f64::from(target_h));
    let ((min_w, min_h), (max_w, max_h)) = mini_size_limits(w, h);
    // SAFETY: `win` is a live NSWindow (caller contract), on the main thread.
    unsafe {
        let mut cur = from_ns_rect(NSWindow::frame(win));
        if centred {
            cur.x += (cur.w - w) / 2.0;
        }
        let next = anchor_top_left_frame(cur, w, h, visible_screen_frame(win));
        win.setMinSize_(NSSize::new(min_w, min_h));
        win.setMaxSize_(NSSize::new(max_w, max_h));
        win.setFrame_display_animate_(to_ns_rect(next), YES, YES);
    }
}

/// Resizes the main window keeping its top-left corner; `target_h <= 0` keeps the height.
pub fn resize_main_window(target_w: f32, target_h: f32) {
    // SAFETY: runs on the main queue; `active_window` yields a live NSWindow for the AppKit calls.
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
    // SAFETY: runs on the main queue; `active_window` yields a live NSWindow for the AppKit calls.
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
    // SAFETY: runs on the main queue; `active_window` yields a live NSWindow for the AppKit calls.
    defer_on_main_queue(move || unsafe {
        if let Some(win) = active_window() {
            apply_sticky_level(win, sticky, saved_behavior.unwrap_or(0));
        }
    });
}

pub fn exit_mini_window(saved: Option<SavedWindowState>) {
    // SAFETY: runs on the main queue; `active_window` yields a live NSWindow for the AppKit calls.
    defer_on_main_queue(move || unsafe {
        let Some(win) = active_window() else { return };
        set_framed(win, true);
        apply_sticky_level(win, false, saved.map(|s| s.collection_behavior).unwrap_or(0));
        set_zoom_enabled(win, true);
        win.setMinSize_(NSSize::new(FULL_MIN_W, FULL_MIN_H));
        win.setMaxSize_(NSSize::new(FULL_MAX_DIM, FULL_MAX_DIM));
        let next = saved.map_or_else(|| anchor_top_left_frame(from_ns_rect(NSWindow::frame(win)), 1360.0, 860.0, visible_screen_frame(win)), |s| s.frame);
        win.setFrame_display_animate_(to_ns_rect(next), YES, YES);
    });
}
