use gpui::{Rgba, rgb, rgba};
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
    pub card: Rgba,
    pub modal: Rgba,
    pub ink: Rgba,
    pub subtle: Rgba,
    pub muted: Rgba,
    pub edge: Rgba,
    pub hairline: Rgba,
    pub row_border: Rgba,
    pub accent: Rgba,
    pub active_bg: Rgba,
    pub primary_btn: Rgba,
    pub primary_ink: Rgba,
    pub badge_bg: Rgba,
    pub badge_border: Rgba,
    pub wave_idle: Rgba,
    pub vol_track: Rgba,
    pub play_btn_bg: Rgba,
    pub play_btn_ink: Rgba,
    pub toast_bg: Rgba,
    pub toast_border: Rgba,
    pub backdrop: Rgba,
}

impl Palette {
    pub fn from_theme(theme: DeckThemeId, mode: ColorMode) -> Self {
        match mode {
            ColorMode::Dark => Self::dark(theme),
            ColorMode::Light => Self::light(theme),
        }
    }

    fn dark(theme: DeckThemeId) -> Self {
        let (canvas, rail, player, card, modal, ink, subtle, muted, edge, accent, active_bg, primary_btn, primary_ink, badge_border, wave_idle, toast_bg, toast_border) = match theme {
            DeckThemeId::ObsidianLavender => (
                0x101014, 0x141419, 0x18181e, 0x1b1b22, 0x1a191f,
                0xf4f3f7, 0xaaa8b5, 0x92909f, 0x2b2a32, 0xcbb5ff,
                0x292431, 0xd1bbfa, 0x22182d, 0x473b56,
                0x625e6a, 0x2b2534, 0x584965,
            ),
            DeckThemeId::WarmAnalogAmber => (
                0x120f0c, 0x17130f, 0x1c1712, 0x221b15, 0x1f1914,
                0xf9f3eb, 0xc2b29f, 0x9c8b78, 0x362b22, 0xf5b971,
                0x302418, 0xf5b971, 0x241709, 0x573f26,
                0x665748, 0x332517, 0x694c2f,
            ),
            DeckThemeId::MidnightCyan => (
                0x0b1015, 0x0f161d, 0x121b24, 0x16212c, 0x131d27,
                0xeef6fb, 0x9db4c7, 0x7c95aa, 0x233342, 0x7dd3fc,
                0x162b3a, 0x7dd3fc, 0x082030, 0x294e66,
                0x4b6275, 0x152c3d, 0x2e5c7a,
            ),
            DeckThemeId::GraphiteStudio => (
                0x141416, 0x19191c, 0x1e1e22, 0x232328, 0x202025,
                0xf4f4f6, 0xb4b4bc, 0x8c8c96, 0x303036, 0xe4e4e7,
                0x2c2c32, 0xf4f4f5, 0x141416, 0x45454f,
                0x5c5c66, 0x2a2a30, 0x4b4b56,
            ),
        };
        let rail_rgb = rgb(rail);
        let accent_rgb = rgb(accent);
        Self {
            canvas: rgb(canvas),
            rail: rail_rgb,
            rail_glass: Rgba { r: rail_rgb.r * 0.5, g: rail_rgb.g * 0.5, b: rail_rgb.b * 0.5, a: 0.84 },
            active_glass: Rgba { a: 0.22, ..accent_rgb },
            card_glass: Rgba { a: 0.30, ..rgb(wave_idle) },
            nav_ink: rgb(0xc8c5d4),
            player: rgb(player),
            card: rgb(card),
            modal: rgb(modal),
            ink: rgb(ink),
            subtle: rgb(subtle),
            muted: rgb(muted),
            edge: rgb(edge),
            hairline: rgba(0xffffff14),
            row_border: rgba(0xffffff0f),
            accent: accent_rgb,
            active_bg: rgb(active_bg),
            primary_btn: rgb(primary_btn),
            primary_ink: rgb(primary_ink),
            badge_bg: Rgba { a: 0.16, ..accent_rgb },
            badge_border: rgb(badge_border),
            wave_idle: rgb(wave_idle),
            vol_track: rgb(0x46434d),
            play_btn_bg: rgb(0xede9f3),
            play_btn_ink: rgb(0x141219),
            toast_bg: rgb(toast_bg),
            toast_border: rgb(toast_border),
            backdrop: rgba(0x07070bcc),
        }
    }

    fn light(theme: DeckThemeId) -> Self {
        let (canvas, rail, player, card, modal, ink, subtle, muted, edge, accent, active_bg, primary_btn, primary_ink, badge_border, wave_idle, toast_bg, toast_border) = match theme {
            DeckThemeId::ObsidianLavender => (
                0xf6f5fa, 0xeeecf5, 0xfbfafe, 0xffffff, 0xffffff,
                0x171522, 0x524e66, 0x6f6b82, 0xdedbe9, 0x6d4aff,
                0xe6e0fa, 0x6d4aff, 0xffffff, 0xd0c3fc,
                0xc8c4d6, 0xffffff, 0xd0c3fc,
            ),
            DeckThemeId::WarmAnalogAmber => (
                0xfaf6f0, 0xf3ece2, 0xfefcf8, 0xffffff, 0xffffff,
                0x221a12, 0x635241, 0x826f5b, 0xe6dac9, 0xb86214,
                0xf5e5d0, 0xb86214, 0xffffff, 0xe3c39b,
                0xd4c7b8, 0xffffff, 0xe3c39b,
            ),
            DeckThemeId::MidnightCyan => (
                0xf3f7fa, 0xe9f0f6, 0xf9fcfe, 0xffffff, 0xffffff,
                0x0f1d28, 0x455c6e, 0x647b8c, 0xd4e1ec, 0x0284c7,
                0xdcf0fb, 0x0284c7, 0xffffff, 0xb4dcf5,
                0xbecfd9, 0xffffff, 0xb4dcf5,
            ),
            DeckThemeId::GraphiteStudio => (
                0xf5f5f7, 0xededf0, 0xfafafb, 0xffffff, 0xffffff,
                0x18181b, 0x52525b, 0x71717a, 0xdcdce2, 0x27272a,
                0xe4e4e7, 0x18181b, 0xffffff, 0xd1d1d6,
                0xc4c4cc, 0xffffff, 0xd1d1d6,
            ),
        };
        let rail_rgb = rgb(rail);
        let accent_rgb = rgb(accent);
        Self {
            canvas: rgb(canvas),
            rail: rail_rgb,
            rail_glass: Rgba {
                r: 0.65 + rail_rgb.r * 0.35,
                g: 0.65 + rail_rgb.g * 0.35,
                b: 0.65 + rail_rgb.b * 0.35,
                a: 0.88,
            },
            active_glass: Rgba { a: 0.16, ..accent_rgb },
            card_glass: Rgba { r: rail_rgb.r * 0.96, g: rail_rgb.g * 0.96, b: rail_rgb.b * 0.96, a: 0.22 },
            nav_ink: rgb(subtle),
            player: rgb(player),
            card: rgb(card),
            modal: rgb(modal),
            ink: rgb(ink),
            subtle: rgb(subtle),
            muted: rgb(muted),
            edge: rgb(edge),
            hairline: rgba(0x00000016),
            row_border: rgba(0x00000010),
            accent: accent_rgb,
            active_bg: rgb(active_bg),
            primary_btn: rgb(primary_btn),
            primary_ink: rgb(primary_ink),
            badge_bg: Rgba { a: 0.11, ..accent_rgb },
            badge_border: rgb(badge_border),
            wave_idle: rgb(wave_idle),
            vol_track: rgb(0xd4d1de),
            play_btn_bg: rgb(ink),
            play_btn_ink: rgb(0xffffff),
            toast_bg: rgb(toast_bg),
            toast_border: rgb(toast_border),
            backdrop: rgba(0x14122055),
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
pub fn sync_native_appearance(mode: ColorMode) {
    use cocoa::appkit::NSApp;
    use cocoa::base::{BOOL, NO, id, nil};
    use cocoa::foundation::{NSAutoreleasePool, NSString};
    use objc::{class, msg_send, sel, sel_impl};

    unsafe {
        let is_main: BOOL = msg_send![class!(NSThread), isMainThread];
        if is_main == NO { return; }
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
