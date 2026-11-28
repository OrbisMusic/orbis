//! `orbis shot`: captures Orbis's own window via `CGWindowListCreateImage` and writes a PNG.

use serde_json::{Value, json};
use std::path::Path;

/// `shot` over `ui.sock`: `{ path: "/abs/file.png" }` -> `{ok, result: {path, width, height}}`.
pub fn shot_command(args: &Value) -> Value {
    let out = args
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "shot: missing 'path'".to_string())
        .and_then(|p| validate_png_path(Path::new(p)))
        .and_then(capture_png);
    match out {
        Ok(result) => json!({ "ok": true, "result": result }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

fn validate_png_path(p: &Path) -> Result<&Path, String> {
    let png = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !p.is_absolute() || !png || p.parent().is_none_or(|d| !d.is_dir()) {
        return Err(format!(
            "shot: {} must be an absolute .png path in an existing directory",
            p.display()
        ));
    }
    Ok(p)
}

#[cfg(not(target_os = "macos"))]
fn capture_png(_: &Path) -> Result<Value, String> {
    Err("shot: window capture is only supported on macOS".into())
}

#[cfg(target_os = "macos")]
fn capture_png(path: &Path) -> Result<Value, String> {
    let (w, h, rgba) = mac::capture_own_window()?;
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("shot: bad pixel buffer")?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| format!("shot: write {}: {e}", path.display()))?;
    Ok(json!({ "path": path, "width": w, "height": h }))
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
        let app = unsafe { NSApp() };
        if app == nil {
            return None;
        }
        let list: id = unsafe { msg_send![app, windows] };
        let count: usize = if list == nil {
            0
        } else {
            unsafe { msg_send![list, count] }
        };
        (0..count).find_map(|i| {
            let win: id = unsafe { msg_send![list, objectAtIndex: i] };
            let visible: BOOL = unsafe { msg_send![win, isVisible] };
            let main: BOOL = unsafe { msg_send![win, canBecomeMainWindow] };
            let n: isize = unsafe { msg_send![win, windowNumber] };
            (visible != NO && main != NO && n > 0).then_some(n as u32)
        })
    }

    pub fn capture_own_window() -> Result<(u32, u32, Vec<u8>), String> {
        let wid = own_window_number()
            .ok_or("shot: no visible Orbis window (headless or before first frame)")?;
        let img = unsafe {
            CGWindowListCreateImage(NULL_RECT, INCLUDING_WINDOW, wid, BOUNDS_IGNORE_FRAMING)
        };
        if img.is_null() {
            return Err("shot: CGWindowListCreateImage returned no image".into());
        }
        let out = unsafe { to_rgba(img) };
        unsafe { CGImageRelease(img) };
        out
    }

    unsafe fn to_rgba(img: *mut c_void) -> Result<(u32, u32, Vec<u8>), String> {
        let (w, h) = unsafe { (CGImageGetWidth(img), CGImageGetHeight(img)) };
        let stride = unsafe { CGImageGetBytesPerRow(img) };
        if w == 0 || h == 0 || unsafe { CGImageGetBitsPerPixel(img) } != 32 {
            return Err("shot: window has no 32-bit frame yet".into());
        }
        let little = unsafe { CGImageGetBitmapInfo(img) } & BYTE_ORDER_MASK == BYTE_ORDER_32_LITTLE;
        let data = unsafe { CGDataProviderCopyData(CGImageGetDataProvider(img)) };
        if data.is_null() {
            return Err("shot: no pixel data".into());
        }
        let len = unsafe { CFDataGetLength(data) } as usize;
        if len < stride * (h - 1) + w * 4 {
            unsafe { CFRelease(data) };
            return Err("shot: truncated pixel data".into());
        }
        let src = unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(data), len) };
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            for px in src[row * stride..].chunks_exact(4).take(w) {
                // shortcut: assumes alpha-first (window captures are premultiplied-first BGRA/ARGB).
                let [r, g, b, a] = if little {
                    [px[2], px[1], px[0], px[3]]
                } else {
                    [px[1], px[2], px[3], px[0]]
                };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        unsafe { CFRelease(data) };
        Ok((w as u32, h as u32, rgba))
    }
}
