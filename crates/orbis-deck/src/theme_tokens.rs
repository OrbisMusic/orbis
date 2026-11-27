use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_FONT_BYTES: u64 = 16 * 1024 * 1024;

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
    pub fn normalize(&mut self) {
        self.corner_radius_px = if self.corner_radius_px.is_finite() {
            self.corner_radius_px.clamp(0.0, 32.0)
        } else {
            12.0
        };
        self.vibrancy_opacity = if self.vibrancy_opacity.is_finite() {
            self.vibrancy_opacity.clamp(0.2, 1.0)
        } else {
            0.82
        };
        self.bevel_px = if self.bevel_px.is_finite() {
            self.bevel_px.clamp(0.0, 8.0)
        } else {
            1.0
        };
        if self.name.len() > 128 {
            self.name = self.name.chars().take(128).collect();
        }
    }

    pub fn from_json_or_default(raw: &str) -> Self {
        let mut t: Self = serde_json::from_str(raw).unwrap_or_default();
        t.normalize();
        t
    }
}

fn is_valid_font_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase) else {
        return false;
    };
    if !matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
        return false;
    }
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file() && m.len() > 0 && m.len() <= MAX_FONT_BYTES)
}

/// Resolves a deck-relative font path strictly inside `deck_dir` (blocks absolute paths, `..`, symlinks).
pub fn resolve_confined_font(deck_dir: &Path, raw: &str) -> Option<PathBuf> {
    let rel = Path::new(raw.trim());
    if rel.as_os_str().is_empty() || rel.is_absolute() {
        return None;
    }
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let candidate = deck_dir.join(rel);
    if !is_valid_font_file(&candidate) {
        return None;
    }
    let dir_canon = fs::canonicalize(deck_dir).ok()?;
    let file_canon = fs::canonicalize(&candidate).ok()?;
    file_canon.starts_with(&dir_canon).then_some(file_canon)
}

/// Registers a deck-confined font file safely via `CoreText.framework`.
pub fn register_deck_font(deck_dir: &Path, raw_font_path: &str) -> bool {
    let Some(safe_path) = resolve_confined_font(deck_dir, raw_font_path) else {
        return false;
    };
    register_custom_font(&safe_path)
}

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
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
        if url.is_null() {
            return false;
        }
        let mut err: *const c_void = std::ptr::null();
        let ok = CTFontManagerRegisterFontsForURL(url, K_CT_FONT_MANAGER_SCOPE_PROCESS, &mut err) != 0;
        if !err.is_null() { CFRelease(err); }
        CFRelease(url);
        ok
    }
}

#[cfg(not(target_os = "macos"))]
pub fn register_custom_font(_font_path: &Path) -> bool {
    false
}
