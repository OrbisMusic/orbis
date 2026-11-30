use crate::theme_metrics::{ThemeMetrics, ThemeScale};
pub use crate::theme_metrics::{parse_hex_rgba, sync_native_appearance};
use gpui::{Pixels, Rgba, rgb, rgba};
use orbis_deck::ResolvedTheme;
use orbis_types::{ColorMode, DeckThemeId};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas: Rgba,
    pub rail: Rgba,
    pub rail_glass: Rgba,
    pub active_glass: Rgba,
    pub card_glass: Rgba,
    pub nav_ink: Rgba,
    pub player: Rgba,
    pub surface: Rgba,
    pub raised: Rgba,
    pub card: Rgba,
    pub modal: Rgba,
    pub hover: Rgba,
    pub ink: Rgba,
    pub subtle: Rgba,
    pub muted: Rgba,
    pub dim: Rgba,
    pub edge: Rgba,
    pub hairline: Rgba,
    pub row_border: Rgba,
    pub accent: Rgba,
    pub accent_ink: Rgba,
    pub active_bg: Rgba,
    pub primary_btn: Rgba,
    pub primary_ink: Rgba,
    pub badge_bg: Rgba,
    pub badge_border: Rgba,
    pub wave_idle: Rgba,
    pub vol_track: Rgba,
    pub play_btn_bg: Rgba,
    pub play_btn_ink: Rgba,
    pub danger: Rgba,
    pub warning: Rgba,
    pub success: Rgba,
    pub toast_bg: Rgba,
    pub toast_border: Rgba,
    pub backdrop: Rgba,
    pub m: ThemeScale,
}

impl Palette {
    pub fn from_theme(theme: DeckThemeId, mode: ColorMode) -> Self {
        let is_light = mode.is_light();
        let hexes = match (is_light, theme) {
            (false, DeckThemeId::ObsidianLavender) => [
                0x101014, 0x141419, 0x18181e, 0x1b1b22, 0x1a191f, 0xf4f3f7, 0xaaa8b5, 0x92909f,
                0x2b2a32, 0xcbb5ff, 0x292431, 0xd1bbfa, 0x22182d, 0x473b56, 0x625e6a, 0x2b2534,
                0x584965,
            ],
            (false, DeckThemeId::WarmAnalogAmber) => [
                0x120f0c, 0x17130f, 0x1c1712, 0x221b15, 0x1f1914, 0xf9f3eb, 0xc2b29f, 0x9c8b78,
                0x362b22, 0xf5b971, 0x302418, 0xf5b971, 0x241709, 0x573f26, 0x665748, 0x332517,
                0x694c2f,
            ],
            (false, DeckThemeId::MidnightCyan) => [
                0x0b1015, 0x0f161d, 0x121b24, 0x16212c, 0x131d27, 0xeef6fb, 0x9db4c7, 0x7c95aa,
                0x233342, 0x7dd3fc, 0x162b3a, 0x7dd3fc, 0x082030, 0x294e66, 0x4b6275, 0x152c3d,
                0x2e5c7a,
            ],
            (false, DeckThemeId::GraphiteStudio) => [
                0x141416, 0x19191c, 0x1e1e22, 0x232328, 0x202025, 0xf4f4f6, 0xb4b4bc, 0x8c8c96,
                0x303036, 0xe4e4e7, 0x2c2c32, 0xf4f4f5, 0x141416, 0x45454f, 0x5c5c66, 0x2a2a30,
                0x4b4b56,
            ],
            (false, DeckThemeId::EmeraldMoss) => [
                0x0c110e, 0x101612, 0x131b16, 0x17201a, 0x141d17, 0xeef7f1, 0xa3baa9, 0x7f9886,
                0x253329, 0x6ee7b7, 0x173024, 0x6ee7b7, 0x062419, 0x285a45, 0x4d6455, 0x162e24,
                0x2f6650,
            ],
            (false, DeckThemeId::RoseQuartz) => [
                0x130e11, 0x181215, 0x1e161a, 0x241a1f, 0x20171c, 0xfaf0f4, 0xc2a9b5, 0x9d8592,
                0x382a31, 0xf9a8d4, 0x33202a, 0xf9a8d4, 0x2b0d1d, 0x5c3448, 0x6a5560, 0x35202b,
                0x6b3a53,
            ],
            (false, DeckThemeId::CoralEmber) => [
                0x130f0e, 0x181311, 0x1e1715, 0x241c19, 0x201916, 0xfaf2ef, 0xc4aea6, 0x9f8880,
                0x382c28, 0xff8b7b, 0x35221d, 0xff8b7b, 0x2b0d08, 0x603830, 0x6b5850, 0x37231e,
                0x704036,
            ],
            (false, DeckThemeId::SapphireBlue) => [
                0x0d0f16, 0x11141c, 0x151923, 0x191e2a, 0x161b26, 0xf0f2fa, 0xa5adc6, 0x8189a6,
                0x272d3e, 0x93b4ff, 0x1c2540, 0x93b4ff, 0x0b1636, 0x2f4170, 0x535b75, 0x1b2540,
                0x34487d,
            ],
            (true, DeckThemeId::ObsidianLavender) => [
                0xf6f5fa, 0xeeecf5, 0xfbfafe, 0xffffff, 0xffffff, 0x171522, 0x524e66, 0x6f6b82,
                0xdedbe9, 0x6d4aff, 0xe6e0fa, 0x6d4aff, 0xffffff, 0xd0c3fc, 0xc8c4d6, 0xffffff,
                0xd0c3fc,
            ],
            (true, DeckThemeId::WarmAnalogAmber) => [
                0xfaf6f0, 0xf3ece2, 0xfefcf8, 0xffffff, 0xffffff, 0x221a12, 0x635241, 0x826f5b,
                0xe6dac9, 0xb86214, 0xf5e5d0, 0xb86214, 0xffffff, 0xe3c39b, 0xd4c7b8, 0xffffff,
                0xe3c39b,
            ],
            (true, DeckThemeId::MidnightCyan) => [
                0xf3f7fa, 0xe9f0f6, 0xf9fcfe, 0xffffff, 0xffffff, 0x0f1d28, 0x455c6e, 0x647b8c,
                0xd4e1ec, 0x0284c7, 0xdcf0fb, 0x0284c7, 0xffffff, 0xb4dcf5, 0xbecfd9, 0xffffff,
                0xb4dcf5,
            ],
            (true, DeckThemeId::GraphiteStudio) => [
                0xf5f5f7, 0xededf0, 0xfafafb, 0xffffff, 0xffffff, 0x18181b, 0x52525b, 0x71717a,
                0xdcdce2, 0x27272a, 0xe4e4e7, 0x18181b, 0xffffff, 0xd1d1d6, 0xc4c4cc, 0xffffff,
                0xd1d1d6,
            ],
            (true, DeckThemeId::EmeraldMoss) => [
                0xf3f8f5, 0xe8f1ec, 0xf9fcfa, 0xffffff, 0xffffff, 0x0f2119, 0x44604f, 0x627d6c,
                0xd3e3d9, 0x059669, 0xd8f3e6, 0x059669, 0xffffff, 0xa7e3c8, 0xbdd3c6, 0xffffff,
                0xa7e3c8,
            ],
            (true, DeckThemeId::RoseQuartz) => [
                0xfbf5f8, 0xf5ebf0, 0xfefafc, 0xffffff, 0xffffff, 0x24121b, 0x664b58, 0x856a77,
                0xecd8e2, 0xdb2777, 0xfbe0ec, 0xdb2777, 0xffffff, 0xf5b8d3, 0xd8c3cd, 0xffffff,
                0xf5b8d3,
            ],
            (true, DeckThemeId::CoralEmber) => [
                0xfbf6f3, 0xf5ece7, 0xfefbf9, 0xffffff, 0xffffff, 0x26150f, 0x684f45, 0x876c62,
                0xeddcd4, 0xd9412e, 0xfde3dc, 0xd9412e, 0xffffff, 0xf5bdb1, 0xdac8c0, 0xffffff,
                0xf5bdb1,
            ],
            (true, DeckThemeId::SapphireBlue) => [
                0xf4f6fb, 0xeaeef7, 0xfafbfe, 0xffffff, 0xffffff, 0x111729, 0x4a536e, 0x68718c,
                0xd7dcec, 0x2563eb, 0xdde7fd, 0x2563eb, 0xffffff, 0xb6cbf8, 0xc3c9db, 0xffffff,
                0xb6cbf8,
            ],
        };
        Self::build_preset(is_light, hexes)
    }

    pub fn from_resolved(theme: &ResolvedTheme) -> Self {
        let c = &theme.colors;
        let fb = Self::from_theme(DeckThemeId::ObsidianLavender, ColorMode::Dark);
        let col = |raw: &str, def: Rgba| parse_hex_rgba(raw).unwrap_or(def);
        let (canvas, card) = (col(&c.canvas, fb.canvas), col(&c.card, fb.card));
        let (raised, wave_idle) = (col(&c.raised, fb.raised), col(&c.wave_idle, fb.wave_idle));
        let badge_border = col(&c.badge_border, fb.badge_border);
        let lum = canvas.r * 0.299 + canvas.g * 0.587 + canvas.b * 0.114;
        Self {
            canvas,
            rail: col(&c.rail, fb.rail),
            rail_glass: col(&c.rail_glass, fb.rail_glass),
            active_glass: col(&c.active_glass, fb.active_glass),
            card_glass: Rgba {
                a: 0.30,
                ..if lum > 0.5 { card } else { wave_idle }
            },
            nav_ink: col(&c.nav_ink, fb.nav_ink),
            player: col(&c.player, fb.player),
            surface: col(&c.surface, fb.surface),
            raised,
            card,
            modal: col(&c.modal, fb.modal),
            hover: col(&c.hover, fb.hover),
            ink: col(&c.ink, fb.ink),
            subtle: col(&c.subtle, fb.subtle),
            muted: col(&c.muted, fb.muted),
            dim: col(&c.dim, fb.dim),
            edge: col(&c.edge, fb.edge),
            hairline: col(&c.hairline, fb.hairline),
            row_border: col(&c.row_border, fb.row_border),
            accent: col(&c.accent, fb.accent),
            accent_ink: col(&c.accent_ink, fb.accent_ink),
            active_bg: col(&c.active_bg, fb.active_bg),
            primary_btn: col(&c.primary_btn, fb.primary_btn),
            primary_ink: col(&c.primary_ink, fb.primary_ink),
            badge_bg: col(&c.badge_bg, fb.badge_bg),
            badge_border,
            wave_idle,
            vol_track: col(&c.vol_track, fb.vol_track),
            play_btn_bg: col(&c.play_btn_bg, fb.play_btn_bg),
            play_btn_ink: col(&c.play_btn_ink, fb.play_btn_ink),
            danger: col(&c.danger, fb.danger),
            warning: col(&c.warning, fb.warning),
            success: col(&c.success, fb.success),
            toast_bg: raised,
            toast_border: badge_border,
            backdrop: col(&c.backdrop, fb.backdrop),
            m: ThemeMetrics::from_resolved(theme, 1.0).scale(),
        }
    }

    pub fn with_metrics(mut self, metrics: &ThemeMetrics) -> Self {
        self.m = metrics.scale();
        self
    }
    pub fn px(self, v: f32) -> Pixels {
        self.m.px(v)
    }
    pub fn text(self, v: f32) -> Pixels {
        self.m.text(v)
    }
    pub fn r(self, v: f32) -> Pixels {
        self.m.r(v)
    }
    pub fn bw(self) -> Pixels {
        self.m.bw()
    }

    fn build_preset(is_light: bool, h: [u32; 17]) -> Self {
        let (rail_rgb, accent_rgb) = (rgb(h[1]), rgb(h[9]));
        let (card_rgb, active_rgb, prim_ink) = (rgb(h[3]), rgb(h[10]), rgb(h[12]));
        let rail_glass = if is_light {
            Rgba {
                r: 0.65 + rail_rgb.r * 0.35,
                g: 0.65 + rail_rgb.g * 0.35,
                b: 0.65 + rail_rgb.b * 0.35,
                a: 0.88,
            }
        } else {
            Rgba {
                r: rail_rgb.r * 0.5,
                g: rail_rgb.g * 0.5,
                b: rail_rgb.b * 0.5,
                a: 0.84,
            }
        };
        Self {
            canvas: rgb(h[0]),
            rail: rail_rgb,
            rail_glass,
            active_glass: Rgba {
                a: if is_light { 0.16 } else { 0.22 },
                ..accent_rgb
            },
            card_glass: if is_light {
                Rgba { r: rail_rgb.r * 0.96, g: rail_rgb.g * 0.96, b: rail_rgb.b * 0.96, a: 0.22 }
            } else {
                Rgba { a: 0.30, ..rgb(h[14]) }
            },
            // Dark: between ink and subtle so the nav carries the theme's hue (a fixed grey read lavender on every theme).
            nav_ink: if is_light { rgb(h[6]) } else { lerp_rgba(rgb(h[5]), rgb(h[6]), 0.55) },
            player: rgb(h[2]),
            surface: card_rgb,
            raised: if is_light { rail_rgb } else { active_rgb },
            card: card_rgb,
            modal: rgb(h[4]),
            hover: active_rgb,
            ink: rgb(h[5]),
            subtle: rgb(h[6]),
            muted: rgb(h[7]),
            dim: rgb(if is_light { h[7] } else { h[14] }),
            edge: rgb(h[8]),
            hairline: rgba(if is_light { 0x00000016 } else { 0xffffff14 }),
            row_border: rgba(if is_light { 0x00000010 } else { 0xffffff0f }),
            accent: accent_rgb,
            accent_ink: prim_ink,
            active_bg: active_rgb,
            primary_btn: rgb(h[11]),
            primary_ink: prim_ink,
            badge_bg: Rgba {
                a: if is_light { 0.11 } else { 0.16 },
                ..accent_rgb
            },
            badge_border: rgb(h[13]),
            wave_idle: rgb(h[14]),
            vol_track: rgb(if is_light { 0xd4d1de } else { 0x46434d }),
            play_btn_bg: rgb(if is_light { h[5] } else { 0xede9f3 }),
            play_btn_ink: rgb(if is_light { 0xffffff } else { 0x141219 }),
            danger: rgb(if is_light { 0xdc2626 } else { 0xf87171 }),
            warning: rgb(if is_light { 0xd97706 } else { 0xfbbf24 }),
            success: rgb(if is_light { 0x16a34a } else { 0x4ade80 }),
            toast_bg: rgb(h[15]),
            toast_border: rgb(h[16]),
            backdrop: rgba(if is_light { 0x14122055 } else { 0x07070bcc }),
            m: ThemeScale::default(),
        }
    }
}

pub fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}
