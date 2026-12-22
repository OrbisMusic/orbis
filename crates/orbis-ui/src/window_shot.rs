//! `orbis shot`: captures Orbis's own window via `CGWindowListCreateImage` and writes a PNG.
// Captures the window through AppKit and CoreGraphics (C/objc APIs).
#![allow(unsafe_code)]

use serde_json::{Value, json};
use std::path::Path;

/// Validates `args["path"]` and captures the main-thread RGBA buffer `(path, w, h, rgba)`.
pub fn capture_raw_args(args: &Value) -> Result<(std::path::PathBuf, u32, u32, Vec<u8>), String> {
    let p = args.get("path").and_then(Value::as_str).ok_or_else(|| "shot: missing 'path'".to_string())?;
    let path = validate_png_path(Path::new(p))?.to_path_buf();
    let (w, h, rgba) = capture_own_window_raw()?;
    Ok((path, w, h, rgba))
}

/// Encodes and writes captured RGBA pixels to `path` (safe to run off the UI thread).
pub fn save_captured_png(path: &Path, w: u32, h: u32, rgba: Vec<u8>) -> Value {
    let out = image::RgbaImage::from_raw(w, h, rgba)
        .ok_or_else(|| "shot: bad pixel buffer".to_string())
        .and_then(|img| img.save_with_format(path, image::ImageFormat::Png).map_err(|e| format!("shot: write {}: {e}", path.display())))
        .map(|()| json!({ "path": path, "width": w, "height": h }));
    match out {
        Ok(result) => json!({ "ok": true, "result": result }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn validate_png_path(p: &Path) -> Result<&Path, String> {
    let png = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !p.is_absolute() || !png || p.parent().is_none_or(|d| !d.is_dir()) {
        return Err(format!("shot: {} must be an absolute .png path in an existing directory", p.display()));
    }
    Ok(p)
}

#[cfg(not(target_os = "macos"))]
fn capture_own_window_raw() -> Result<(u32, u32, Vec<u8>), String> {
    Err("shot: window capture is only supported on macOS".into())
}

#[cfg(target_os = "macos")]
fn capture_own_window_raw() -> Result<(u32, u32, Vec<u8>), String> {
    mac::capture_own_window()
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
mod mac {
    use cocoa::appkit::NSApp;
    use cocoa::base::{id, nil};
    use objc::runtime::{BOOL, NO};
    use objc::{msg_send, sel, sel_impl};
    use std::ffi::c_void;

    #[repr(C)]
    struct CGRect([f64; 4]);
    const NULL_RECT: CGRect = CGRect([f64::INFINITY, f64::INFINITY, 0.0, 0.0]);
    const INCLUDING_WINDOW: u32 = 1 << 3;
    const BOUNDS_IGNORE_FRAMING: u32 = 1;
    const ALPHA_MASK: u32 = 0x1F;
    const BYTE_ORDER_MASK: u32 = 0x7000;
    const BYTE_ORDER_32_LITTLE: u32 = 2 << 12;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCreateImage(r: CGRect, o: u32, w: u32, i: u32) -> *mut c_void;
        fn CGImageGetWidth(i: *mut c_void) -> usize;
        fn CGImageGetHeight(i: *mut c_void) -> usize;
        fn CGImageGetBytesPerRow(i: *mut c_void) -> usize;
        fn CGImageGetBitsPerPixel(i: *mut c_void) -> usize;
        fn CGImageGetBitmapInfo(i: *mut c_void) -> u32;
        fn CGImageGetDataProvider(i: *mut c_void) -> *mut c_void;
        fn CGDataProviderCopyData(p: *mut c_void) -> *mut c_void;
        fn CGImageRelease(i: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataGetBytePtr(d: *mut c_void) -> *const u8;
        fn CFDataGetLength(d: *mut c_void) -> isize;
        fn CFRelease(d: *mut c_void);
    }

    /// First visible main-capable NSWindow number; must run on the main (GPUI) thread.
    fn own_window_number() -> Option<u32> {
        // SAFETY: called on the main thread (see the doc comment), where NSApp is valid.
        let app = unsafe { NSApp() };
        if app == nil {
            return None;
        }
        // SAFETY: `app` is the non-nil NSApp.
        let list: id = unsafe { msg_send![app, windows] };
        // SAFETY: `list` is checked non-nil before `count`.
        let count: usize = if list == nil { 0 } else { unsafe { msg_send![list, count] } };
        (0..count).find_map(|i| {
            // SAFETY: `i < count`, so `objectAtIndex:` stays in bounds.
            let win: id = unsafe { msg_send![list, objectAtIndex: i] };
            // SAFETY: `win` is an NSWindow from the app's window list.
            let visible: BOOL = unsafe { msg_send![win, isVisible] };
            // SAFETY: `win` is an NSWindow from the app's window list.
            let main: BOOL = unsafe { msg_send![win, canBecomeMainWindow] };
            // SAFETY: `win` is an NSWindow from the app's window list.
            let n: isize = unsafe { msg_send![win, windowNumber] };
            (visible != NO && main != NO && n > 0).then_some(n as u32)
        })
    }

    pub fn capture_own_window() -> Result<(u32, u32, Vec<u8>), String> {
        let wid = own_window_number().ok_or("shot: no visible Orbis window (headless or before first frame)")?;
        // SAFETY: CoreGraphics call with plain values; the result is null-checked below.
        let img = unsafe { CGWindowListCreateImage(NULL_RECT, INCLUDING_WINDOW, wid, BOUNDS_IGNORE_FRAMING) };
        if img.is_null() {
            return Err("shot: CGWindowListCreateImage returned no image".into());
        }
        // SAFETY: `img` is a non-null CGImage owned here.
        let out = unsafe { to_rgba(img) };
        // SAFETY: balances the +1 from `CGWindowListCreateImage`, after `to_rgba` is done with it.
        unsafe { CGImageRelease(img) };
        out
    }

    /// # Safety
    /// `img` must be a valid CGImage that outlives the call.
    unsafe fn to_rgba(img: *mut c_void) -> Result<(u32, u32, Vec<u8>), String> {
        // SAFETY: `img` is the non-null CGImage from `capture_own_window`, released only after `to_rgba` returns.
        let (w, h) = unsafe { (CGImageGetWidth(img), CGImageGetHeight(img)) };
        // SAFETY: `img` is the non-null CGImage from `capture_own_window`, released only after `to_rgba` returns.
        let stride = unsafe { CGImageGetBytesPerRow(img) };
        // SAFETY: `img` is the non-null CGImage from `capture_own_window`, released only after `to_rgba` returns.
        if w == 0 || h == 0 || unsafe { CGImageGetBitsPerPixel(img) } != 32 {
            return Err("shot: window has no 32-bit frame yet".into());
        }
        // SAFETY: `img` is the non-null CGImage from `capture_own_window`, released only after `to_rgba` returns.
        let info = unsafe { CGImageGetBitmapInfo(img) };
        // Premultiplied last, last, none-skip-last: window captures have alpha first, and that is all that is read below.
        if matches!(info & ALPHA_MASK, 1 | 3 | 5) {
            return Err("shot: the pixels have alpha last".into());
        }
        let little = info & BYTE_ORDER_MASK == BYTE_ORDER_32_LITTLE;
        // SAFETY: `img` is the non-null CGImage from `capture_own_window`, released only after `to_rgba` returns.
        let data = unsafe { CGDataProviderCopyData(CGImageGetDataProvider(img)) };
        if data.is_null() {
            return Err("shot: no pixel data".into());
        }
        // SAFETY: `data` is the non-null CFData copied above.
        let len = unsafe { CFDataGetLength(data) } as usize;
        if len < stride * (h - 1) + w * 4 {
            // SAFETY: `data` is the CFData copied above, released once on this path.
            unsafe { CFRelease(data) };
            return Err("shot: truncated pixel data".into());
        }
        // SAFETY: `data` is alive until the release below and holds `len` bytes at its byte pointer.
        let src = unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(data), len) };
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            for px in src[row * stride..].as_chunks::<4>().0.iter().take(w) {
                let [r, g, b, a] = if little { [px[2], px[1], px[0], px[3]] } else { [px[1], px[2], px[3], px[0]] };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        // SAFETY: `data` is the CFData copied above, released once on this path after `src` is no longer used.
        unsafe { CFRelease(data) };
        Ok((w as u32, h as u32, rgba))
    }
}
