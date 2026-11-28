use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShaderMode {
    #[default]
    None,
    AnalogVu,
    PhosphorSpectrum,
    RetroLcd,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeckTheme {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub accent_hex: u32,
    pub canvas_hex: u32,
    pub surface_hex: u32,
    pub text_hex: u32,
    pub muted_hex: u32,
    pub corner_radius_px: f32,
    pub vibrancy_opacity: f32,
    pub bevel_px: f32,
    pub custom_font_path: Option<String>,
    pub shader_mode: ShaderMode,
}

impl Default for DeckTheme {
    fn default() -> Self {
        Self {
            id: "studio-reference".into(),
            name: "Studio Reference".into(),
            builtin: true,
            accent_hex: 0xA78BFA,
            canvas_hex: 0x0E0E12,
            surface_hex: 0x16161C,
            text_hex: 0xF4F4F8,
            muted_hex: 0x8A8A9A,
            corner_radius_px: 12.0,
            vibrancy_opacity: 0.82,
            bevel_px: 1.0,
            custom_font_path: None,
            shader_mode: ShaderMode::None,
        }
    }
}

impl DeckTheme {
    pub fn from_json_or_default(raw: &str) -> Self {
        serde_json::from_str(raw).unwrap_or_default()
    }
}

/// Registers a deck-bundled `.ttf`/`.otf` font dynamically via macOS `CoreText.framework` (process scope).
#[cfg(target_os = "macos")]
pub fn register_custom_font(font_path: &Path) -> bool {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    if !font_path.exists() {
        return false;
    }
    const K_CT_FONT_MANAGER_SCOPE_PROCESS: u32 = 1;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            alloc: *const c_void,
            buf: *const u8,
            len: isize,
            is_dir: u8,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerRegisterFontsForURL(
            font_url: *const c_void,
            scope: u32,
            error: *mut *const c_void,
        ) -> u8;
    }
    let bytes = font_path.as_os_str().as_bytes();
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(
            std::ptr::null(),
            bytes.as_ptr(),
            bytes.len() as isize,
            0,
        );
        if url.is_null() {
            return false;
        }
        let mut err: *const c_void = std::ptr::null();
        let ok =
            CTFontManagerRegisterFontsForURL(url, K_CT_FONT_MANAGER_SCOPE_PROCESS, &mut err) != 0;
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
