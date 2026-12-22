//! The AppKit calls behind the skin's windows, addressed by window number: 0 (no window) and below (tests) do nothing.
//! `dress`, `framed`, `set_frames` and `show` make AppKit call gpui back, so run them with no `App` borrowed.
#![cfg_attr(target_os = "macos", allow(unsafe_code))]

use crate::mini_player::WindowFrame;

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod sys {
    use super::WindowFrame;
    use crate::desktop_widgets::window_ctl::ns_window;
    use cocoa::appkit::NSApp;
    use cocoa::base::{NO, YES, id, nil};
    use cocoa::foundation::{NSPoint, NSRect, NSSize};
    use objc::{class, msg_send, sel, sel_impl};

    fn find(number: isize) -> Option<id> {
        if number <= 0 {
            return None;
        }
        // SAFETY: called on the main thread; NSApp looks the number up in its own windows and answers nil when unknown.
        let win: id = unsafe { msg_send![NSApp(), windowWithWindowNumber: number] };
        (win != nil).then_some(win)
    }

    fn rect(r: NSRect) -> WindowFrame {
        WindowFrame { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height }
    }

    pub fn number(window: &gpui::Window) -> isize {
        // SAFETY: `ns_window` yields the live NSWindow of a gpui window, on the main thread.
        ns_window(window).map_or(0, |w| unsafe { msg_send![w, windowNumber] })
    }

    pub fn dress(number: isize) {
        let Some(w) = find(number) else { return };
        // SAFETY: `w` is a live NSWindow, on the main thread; the first responder read before the style change (which
        // resets it) is one of its own views.
        unsafe {
            let responder: id = msg_send![w, firstResponder];
            let _: () = msg_send![w, setStyleMask: 0u64];
            let _: () = msg_send![w, makeFirstResponder: responder];
            let _: () = msg_send![w, setExcludedFromWindowsMenu: YES];
        }
    }

    pub fn frame(number: isize) -> Option<WindowFrame> {
        let w = find(number)?;
        // SAFETY: `w` is a live NSWindow, on the main thread.
        let visible: bool = unsafe { msg_send![w, isVisible] };
        if visible { last_frame(number) } else { None }
    }

    pub fn last_frame(number: isize) -> Option<WindowFrame> {
        let w = find(number)?;
        // SAFETY: `w` is a live NSWindow, on the main thread.
        Some(rect(unsafe { msg_send![w, frame] }))
    }

    pub fn set_frames(frames: &[(isize, WindowFrame)]) {
        for (n, f) in frames {
            let Some(w) = find(*n) else { continue };
            let r = NSRect::new(NSPoint::new(f.x.round(), f.y.round()), NSSize::new(f.w.round(), f.h.round()));
            // SAFETY: `w` is a live NSWindow, on the main thread.
            unsafe {
                let _: () = msg_send![w, setFrame: r display: YES];
            }
        }
    }

    pub fn show(number: isize, on: bool) {
        let Some(w) = find(number) else { return };
        // SAFETY: `w` is a live NSWindow, on the main thread; nil is a valid sender.
        unsafe {
            let _: () = if on { msg_send![w, makeKeyAndOrderFront: nil] } else { msg_send![w, orderOut: nil] };
        }
    }

    pub fn float(number: isize, on: bool) {
        let Some(w) = find(number) else { return };
        // SAFETY: `w` is a live NSWindow, on the main thread; 3 is NSFloatingWindowLevel, 0 the normal level.
        unsafe {
            let _: () = msg_send![w, setLevel: if on { 3i64 } else { 0i64 }];
            let _: () = msg_send![w, setHidesOnDeactivate: NO];
        }
    }

    pub fn shadow(number: isize, on: bool) {
        let Some(w) = find(number) else { return };
        // SAFETY: `w` is a live NSWindow, on the main thread.
        unsafe {
            let _: () = msg_send![w, setHasShadow: if on { YES } else { NO }];
        }
    }

    pub fn framed(number: isize, on: bool) {
        // Titled (which rounds the corners) and resizable; the other bits still tell the app window from the small ones.
        const FRAME: u64 = 1 | 1 << 3;
        let Some(w) = find(number) else { return };
        // SAFETY: `w` is a live NSWindow, on the main thread; the first responder read before the style change (which
        // resets it) is one of its own views.
        unsafe {
            let responder: id = msg_send![w, firstResponder];
            let mask: u64 = msg_send![w, styleMask];
            let _: () = msg_send![w, setStyleMask: if on { mask | FRAME } else { mask & !FRAME }];
            let _: () = msg_send![w, makeFirstResponder: responder];
            let _: () = msg_send![w, setMovable: if on { YES } else { NO }];
        }
    }

    pub fn mouse() -> ((f64, f64), WindowFrame) {
        // SAFETY: class methods read on the main thread; the screens are nil-checked and `i` stays below their count.
        unsafe {
            let p: NSPoint = msg_send![class!(NSEvent), mouseLocation];
            let screens: id = msg_send![class!(NSScreen), screens];
            let count: usize = if screens == nil { 0 } else { msg_send![screens, count] };
            let mut visible = WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
            for i in 0..count {
                let s: id = msg_send![screens, objectAtIndex: i];
                let full = rect(msg_send![s, frame]);
                let here = p.x >= full.x && p.x <= full.x + full.w && p.y >= full.y && p.y <= full.y + full.h;
                if i == 0 || here {
                    visible = rect(msg_send![s, visibleFrame]);
                }
            }
            ((p.x, p.y), visible)
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod sys {
    use super::WindowFrame;

    pub fn number(_: &gpui::Window) -> isize {
        0
    }
    pub fn dress(_: isize) {}
    pub fn frame(_: isize) -> Option<WindowFrame> {
        None
    }
    pub fn last_frame(_: isize) -> Option<WindowFrame> {
        None
    }
    pub fn set_frames(_: &[(isize, WindowFrame)]) {}
    pub fn show(_: isize, _: bool) {}
    pub fn float(_: isize, _: bool) {}
    pub fn shadow(_: isize, _: bool) {}
    pub fn framed(_: isize, _: bool) {}
    pub fn mouse() -> ((f64, f64), WindowFrame) {
        ((0.0, 0.0), WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 })
    }
}

/// The window's number, by which the other calls find it.
pub fn number(window: &gpui::Window) -> isize {
    if cfg!(test) {
        // A test window has no NSWindow; no number below 1 is looked up.
        return -1 - window.window_handle().window_id().as_u64() as isize;
    }
    sys::number(window)
}

/// Makes a window a bare rectangle: no title bar, no rounded corners.
pub fn dress(number: isize) {
    sys::dress(number);
}

/// The window's frame while it is on screen.
pub fn frame(number: isize) -> Option<WindowFrame> {
    sys::frame(number)
}

/// The window's frame, on screen or not.
pub fn last_frame(number: isize) -> Option<WindowFrame> {
    sys::last_frame(number)
}

pub fn set_frames(frames: &[(isize, WindowFrame)]) {
    sys::set_frames(frames);
}

/// Brings the window to the front as the key window, or takes it off screen.
pub fn show(number: isize, on: bool) {
    sys::show(number, on);
}

/// Keeps the window above those of other apps.
pub fn float(number: isize, on: bool) {
    sys::float(number, on);
}

/// Gives the window a shadow or none.
pub fn shadow(number: isize, on: bool) {
    sys::shadow(number, on);
}

/// Gives the app window its macOS frame back or takes it away: square corners like the small windows, and only the skin's own
/// magnetic dragging and corner grip, which also goes below the app's least size.
pub fn framed(number: isize, on: bool) {
    sys::framed(number, on);
}

/// The pointer in screen coordinates and the usable area of the screen under it.
pub fn mouse() -> ((f64, f64), WindowFrame) {
    sys::mouse()
}
