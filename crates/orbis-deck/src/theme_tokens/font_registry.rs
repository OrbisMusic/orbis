//! Process-scope font registration through CoreText (Apple API, hence `unsafe`).
#![allow(unsafe_code)]

use super::is_valid_font_file;
use std::path::Path;

/// Registers a verified regular `.ttf`/`.otf`/`.ttc` font via macOS `CoreText.framework` (process scope).
#[cfg(target_os = "macos")]
pub fn register_custom_font(font_path: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    if !is_valid_font_file(font_path) {
        return false;
    }
    const K_CT_FONT_MANAGER_SCOPE_PROCESS: u32 = 1;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, buf: *const u8, len: isize, is_dir: u8) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerRegisterFontsForURL(font_url: *const c_void, scope: u32, error: *mut *const c_void) -> u8;
    }
    let bytes = font_path.as_os_str().as_bytes();
    // SAFETY: `bytes` outlives the call that copies it into `url`; `url` is checked for null and
    // released exactly once; `err` is either null or a CFError we own and release once.
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
        if url.is_null() {
            return false;
        }
        let mut err: *const c_void = std::ptr::null();
        let ok = CTFontManagerRegisterFontsForURL(url, K_CT_FONT_MANAGER_SCOPE_PROCESS, &mut err) != 0;
        if !err.is_null() {
            CFRelease(err);
        }
        CFRelease(url);
        ok
    }
}

#[cfg(not(target_os = "macos"))]
pub fn register_custom_font(_font_path: &Path) -> bool {
    false
}
