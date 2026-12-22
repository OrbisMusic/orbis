//! AppKit plumbing for widget windows: desktop level, all Spaces, occlusion.
// Configures widget NSWindows through AppKit (objc) and CoreGraphics.
#![allow(unsafe_code)]

use gpui::Window;

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod macos {
    use cocoa::base::{NO, YES, id, nil};
    use objc::{class, msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowLevelForKey(key: i32) -> i32;
    }
    const DESKTOP_ICON_LEVEL_KEY: i32 = 18;
    const CAN_JOIN_ALL_SPACES: u64 = 1 << 0;
    const STATIONARY: u64 = 1 << 4;
    const IGNORES_CYCLE: u64 = 1 << 6;
    const OCCLUSION_VISIBLE: u64 = 1 << 1;

    pub(crate) fn ns_window(window: &gpui::Window) -> Option<id> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(h) = handle.as_raw() else { return None };
        let view = h.ns_view.as_ptr() as id;
        // SAFETY: `view` is the live NSView from the gpui window handle.
        let win: id = unsafe { msg_send![view, window] };
        (win != nil).then_some(win)
    }

    /// Level just above Finder's desktop icons, under every normal window.
    pub fn widget_level() -> i64 {
        // SAFETY: CoreGraphics lookup of a constant window level, no pointers involved.
        unsafe { CGWindowLevelForKey(DESKTOP_ICON_LEVEL_KEY) as i64 + 1 }
    }

    pub fn pin(window: &gpui::Window, level_offset: i64) {
        let Some(win) = ns_window(window) else { return };
        // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            let _: () = msg_send![win, setLevel: widget_level() + level_offset];
            let _: () = msg_send![win, setCollectionBehavior: CAN_JOIN_ALL_SPACES | STATIONARY | IGNORES_CYCLE];
            let _: () = msg_send![win, setHasShadow: NO];
            let _: () = msg_send![win, setOpaque: NO];
            let clear: id = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![win, setBackgroundColor: clear];
            let _: () = msg_send![win, setExcludedFromWindowsMenu: YES];
            let _: () = msg_send![win, setHidesOnDeactivate: NO];
        }));
    }

    pub fn drop_shadow(window: &gpui::Window) {
        if let Some(win) = ns_window(window) {
            // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
            unsafe {
                let _: () = msg_send![win, setHasShadow: NO];
            }
        }
    }

    pub fn is_occluded(window: &gpui::Window) -> bool {
        let Some(win) = ns_window(window) else { return false };
        // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
        let state: u64 = unsafe { msg_send![win, occlusionState] };
        state & OCCLUSION_VISIBLE == 0
    }

    pub fn order_out(window: &gpui::Window) {
        if let Some(win) = ns_window(window) {
            // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
            unsafe {
                let _: () = msg_send![win, orderOut: nil];
            }
        }
    }

    pub fn order_front(window: &gpui::Window) {
        if let Some(win) = ns_window(window) {
            // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
            unsafe {
                let _: () = msg_send![win, makeKeyAndOrderFront: nil];
            }
        }
    }

    pub fn is_visible(window: &gpui::Window) -> bool {
        ns_window(window).is_some_and(|w| {
            // SAFETY: `win` is the non-nil NSWindow behind a live gpui window, used on the main thread.
            let v: bool = unsafe { msg_send![w, isVisible] };
            v
        })
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::ns_window;

/// Puts a widget window on the desktop layer (`level_offset` -1 for the edit overlay under widgets).
pub fn pin_to_desktop(window: &Window, level_offset: i64) {
    #[cfg(target_os = "macos")]
    macos::pin(window, level_offset);
    #[cfg(not(target_os = "macos"))]
    let _ = (window, level_offset);
}

/// Removes the AppKit window shadow, which outlines a transparent window's whole frame.
pub fn drop_shadow(window: &Window) {
    #[cfg(target_os = "macos")]
    macos::drop_shadow(window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// `true` when another window fully covers this one; meters stop animating then.
pub fn is_occluded(window: &Window) -> bool {
    #[cfg(target_os = "macos")]
    return macos::is_occluded(window);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        false
    }
}

/// Hides a window without destroying it (main window while widgets live on).
pub fn order_out(window: &Window) {
    #[cfg(target_os = "macos")]
    macos::order_out(window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

pub fn order_front(window: &Window) {
    #[cfg(target_os = "macos")]
    macos::order_front(window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

pub fn is_visible(window: &Window) -> bool {
    #[cfg(target_os = "macos")]
    return macos::is_visible(window);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        true
    }
}
