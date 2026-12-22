// Sets the app appearance through AppKit (objc).
#![allow(unsafe_code)]
use gpui::{Pixels, Rgba, SharedString, px};
use orbis_deck::ResolvedTheme;
use orbis_types::ColorMode;

pub const DEFAULT_BASE_FONT_SIZE: f32 = 13.5;
pub const DEFAULT_UI_FONT: &str = ".SystemUIFont";
#[cfg(target_os = "macos")]
pub const DEFAULT_MONO_FONT: &str = "Menlo";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_MONO_FONT: &str = "monospace";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeScale {
    pub zoom: f32,
    pub base_size: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub border_w: f32,
}

impl Default for ThemeScale {
    fn default() -> Self {
        Self { zoom: 1.0, base_size: DEFAULT_BASE_FONT_SIZE, radius_sm: 6.0, radius_md: 12.0, radius_lg: 15.0, border_w: 1.0 }
    }
}

impl ThemeScale {
    pub fn px(self, v: f32) -> Pixels {
        px(v * self.zoom)
    }

    pub fn text(self, v: f32) -> Pixels {
        px(v * self.zoom * (self.base_size / DEFAULT_BASE_FONT_SIZE))
    }

    pub fn r(self, v: f32) -> Pixels {
        if self.radius_md <= 0.0 {
            px(0.0)
        } else if v >= 900.0 {
            px(v)
        } else {
            px(v * (self.radius_md / 12.0) * self.zoom)
        }
    }

    pub fn bw(self) -> Pixels {
        if self.border_w <= 0.0 { px(0.0) } else { px((self.border_w * self.zoom).max(1.0)) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeMetrics {
    pub zoom: f32,
    pub base_size: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub border_w: f32,
    pub ui_font: SharedString,
    pub mono_font: SharedString,
}

impl Default for ThemeMetrics {
    fn default() -> Self {
        let s = ThemeScale::default();
        Self {
            zoom: s.zoom,
            base_size: s.base_size,
            radius_sm: s.radius_sm,
            radius_md: s.radius_md,
            radius_lg: s.radius_lg,
            border_w: s.border_w,
            ui_font: SharedString::new_static(DEFAULT_UI_FONT),
            mono_font: SharedString::new_static(DEFAULT_MONO_FONT),
        }
    }
}

impl ThemeMetrics {
    pub fn from_resolved(theme: &ResolvedTheme, zoom: f32) -> Self {
        let zoom = if zoom.is_finite() { zoom.clamp(0.5, 2.5) } else { 1.0 };
        let b = theme.typography.base_size;
        let base_size = if b.is_finite() { b.clamp(9.0, 24.0) } else { DEFAULT_BASE_FONT_SIZE };
        let r = theme.chrome.corner_radius;
        let radius_md = if r.is_finite() { r.max(0.0) } else { 12.0 };
        let bw = theme.chrome.border_width;
        let border_w = if bw.is_finite() { bw.max(0.0) } else { 1.0 };
        Self {
            zoom,
            base_size,
            radius_sm: (radius_md * 0.5).max(0.0),
            radius_md,
            radius_lg: (radius_md * 1.25).max(0.0),
            border_w,
            ui_font: clean_font(theme.typography.ui_font.as_deref(), DEFAULT_UI_FONT),
            mono_font: clean_font(theme.typography.mono_font.as_deref(), DEFAULT_MONO_FONT),
        }
    }

    pub fn scale(&self) -> ThemeScale {
        ThemeScale {
            zoom: self.zoom,
            base_size: self.base_size,
            radius_sm: self.radius_sm,
            radius_md: self.radius_md,
            radius_lg: self.radius_lg,
            border_w: self.border_w,
        }
    }

    pub fn px(&self, v: f32) -> Pixels {
        self.scale().px(v)
    }

    pub fn text(&self, v: f32) -> Pixels {
        self.scale().text(v)
    }

    pub fn r(&self, v: f32) -> Pixels {
        self.scale().r(v)
    }

    pub fn bw(&self) -> Pixels {
        self.scale().bw()
    }
}

fn clean_font(raw: Option<&str>, fallback: &'static str) -> SharedString {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => SharedString::from(name.to_string()),
        None => SharedString::new_static(fallback),
    }
}

/// Parses CSS hex colors (`#rgb`, `#rrggbb`, `#rrggbbaa`) into GPUI `Rgba`.
pub fn parse_hex_rgba(raw: &str) -> Option<Rgba> {
    let hex = raw.trim().strip_prefix('#').unwrap_or_else(|| raw.trim());
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(gpui::rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)))
        }
        6 => u32::from_str_radix(hex, 16).ok().map(gpui::rgb),
        8 => u32::from_str_radix(hex, 16).ok().map(gpui::rgba),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
pub fn sync_native_appearance(mode: ColorMode) {
    use cocoa::{
        appkit::NSApp,
        base::{BOOL, NO, id, nil},
        foundation::{NSAutoreleasePool, NSString},
    };
    use objc::{class, msg_send, sel, sel_impl};
    // SAFETY: plain AppKit messages to class objects and NSApp; returns before touching NSApp off the main thread,
    // and the string we alloc is released inside the pool.
    unsafe {
        let is_main: BOOL = msg_send![class!(NSThread), isMainThread];
        if is_main == NO {
            return;
        }
        let pool = NSAutoreleasePool::new(nil);
        let name = if mode.is_light() { "NSAppearanceNameAqua" } else { "NSAppearanceNameDarkAqua" };
        let ns_name: id = NSString::alloc(nil).init_str(name);
        let appearance: id = msg_send![class!(NSAppearance), appearanceNamed: ns_name];
        let app = NSApp();
        if app != nil && appearance != nil {
            let _: () = msg_send![app, setAppearance: appearance];
        }
        let _: () = msg_send![ns_name, release];
        let _: () = msg_send![pool, drain];
    }
}

#[cfg(not(target_os = "macos"))]
pub fn sync_native_appearance(_mode: ColorMode) {}

/// macOS "Reduce Motion": nothing should move by itself.
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
pub fn reduce_motion() -> bool {
    use cocoa::base::{BOOL, NO, id};
    use objc::{class, msg_send, sel, sel_impl};
    // SAFETY: reads a BOOL property of the shared NSWorkspace, which lives as long as the app.
    unsafe {
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let on: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        on != NO
    }
}

#[cfg(not(target_os = "macos"))]
pub fn reduce_motion() -> bool {
    false
}
