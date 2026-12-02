use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{ColorMode, DeckThemeId, LayoutSlots, LocaleId};

#[derive(Clone, Copy)]
pub struct LayoutSlotDef {
    pub id_suffix: &'static str,
    pub label_key: &'static str,
    pub desc_key: &'static str,
    pub get: fn(LayoutSlots) -> bool,
    pub toggle: fn(&mut LayoutSlots),
}

pub const LAYOUT_SLOT_DEFS: [LayoutSlotDef; 8] = [
    LayoutSlotDef {
        id_suffix: "blur",
        label_key: "modal.slot_sidebar_blur",
        desc_key: "settings.slot_sidebar_blur_desc",
        get: |s| s.sidebar_blur,
        toggle: |s| s.sidebar_blur = !s.sidebar_blur,
    },
    LayoutSlotDef {
        id_suffix: "logo",
        label_key: "modal.slot_logo_pulse",
        desc_key: "settings.slot_logo_pulse_desc",
        get: |s| s.logo_pulse,
        toggle: |s| s.logo_pulse = !s.logo_pulse,
    },
    LayoutSlotDef {
        id_suffix: "menubar",
        label_key: "modal.slot_menubar",
        desc_key: "settings.slot_menubar_desc",
        get: |s| s.show_menubar_marquee,
        toggle: |s| s.show_menubar_marquee = !s.show_menubar_marquee,
    },
    LayoutSlotDef {
        id_suffix: "dock",
        label_key: "modal.slot_dock_cover",
        desc_key: "settings.slot_dock_cover_desc",
        get: |s| s.dock_cover_art,
        toggle: |s| s.dock_cover_art = !s.dock_cover_art,
    },
    LayoutSlotDef {
        id_suffix: "hero",
        label_key: "modal.slot_hero",
        desc_key: "settings.slot_hero_desc",
        get: |s| s.show_hero,
        toggle: |s| s.show_hero = !s.show_hero,
    },
    LayoutSlotDef {
        id_suffix: "shelf",
        label_key: "modal.slot_shelf",
        desc_key: "settings.slot_shelf_desc",
        get: |s| s.show_shelf,
        toggle: |s| s.show_shelf = !s.show_shelf,
    },
    LayoutSlotDef {
        id_suffix: "next",
        label_key: "modal.slot_up_next",
        desc_key: "settings.slot_next_desc",
        get: |s| s.show_up_next,
        toggle: |s| s.show_up_next = !s.show_up_next,
    },
    LayoutSlotDef {
        id_suffix: "spectro",
        label_key: "modal.slot_player_spectrogram",
        desc_key: "settings.slot_player_spectrogram_desc",
        get: |s| s.player_spectrogram,
        toggle: |s| s.player_spectrogram = !s.player_spectrogram,
    },
];

pub const HOME_MODULE_DEFS: [LayoutSlotDef; 4] = [
    LayoutSlotDef {
        id_suffix: "home-recent",
        label_key: "home.recent_title",
        desc_key: "settings.home_recent_desc",
        get: |s| s.home_recent,
        toggle: |s| s.home_recent = !s.home_recent,
    },
    LayoutSlotDef {
        id_suffix: "home-artists",
        label_key: "home.artists_title",
        desc_key: "settings.home_artists_desc",
        get: |s| s.home_artists,
        toggle: |s| s.home_artists = !s.home_artists,
    },
    LayoutSlotDef {
        id_suffix: "home-rated",
        label_key: "home.rated_title",
        desc_key: "settings.home_rated_desc",
        get: |s| s.home_rated,
        toggle: |s| s.home_rated = !s.home_rated,
    },
    LayoutSlotDef {
        id_suffix: "home-stats",
        label_key: "home.stats_title",
        desc_key: "settings.home_stats_desc",
        get: |s| s.home_stats,
        toggle: |s| s.home_stats = !s.home_stats,
    },
];

/// Theme Pack row (accent palette + surface tone); lives in Settings → Look & Feel.
pub(super) fn render_theme_pack_row(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mode = app.session.color_mode;
    let theme_cards = DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = app.session.theme == th;
            let preview = Palette::from_theme(th, mode);
            div()
                .id(("set-theme", idx))
                .flex_1()
                .min_w(p.px(140.0))
                .p(p.px(11.0))
                .rounded(p.r(10.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(9.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(div().size(p.px(14.0)).rounded(p.r(999.0)).bg(preview.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();

    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "settings.theme_pack_desc")))
        .child(div().flex().flex_wrap().gap(p.px(10.0)).children(theme_cards))
        .into_any_element()
}

pub fn render_general_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mode = app.session.color_mode;
    let slots = app.session.slots;

    let mode_ctrl = segment_group(
        vec![
            segment_btn("set-mode-dark", t(loc, "settings.dark"), mode == ColorMode::Dark, p, |a, _| a.set_color_mode(ColorMode::Dark), cx),
            segment_btn("set-mode-light", t(loc, "settings.light"), mode == ColorMode::Light, p, |a, _| a.set_color_mode(ColorMode::Light), cx),
        ],
        p,
    );

    let lang_items = LocaleId::ALL
        .into_iter()
        .map(|l| {
            segment_btn(
                format!("set-lang-{}", l.code()),
                locale_name(l),
                loc == l,
                p,
                move |a, cx| {
                    a.set_locale(l, cx);
                },
                cx,
            )
        })
        .collect();
    let lang_ctrl = segment_group(lang_items, p);

    let appearance_card = section_card(
        t(loc, "settings.sec.appearance"),
        vec![
            setting_row(t(loc, "settings.color_mode"), t(loc, "settings.color_mode_desc"), mode_ctrl, false, p),
            setting_row(t(loc, "settings.language"), t(loc, "settings.language_desc"), lang_ctrl, false, p),
        ],
        p,
    );

    let home_rows: Vec<AnyElement> = HOME_MODULE_DEFS
        .into_iter()
        .map(|def| {
            let toggle = def.toggle;
            let sw = toggle_switch(
                format!("set-sl-{}", def.id_suffix),
                (def.get)(slots),
                p,
                move |a, _| {
                    toggle(&mut a.session.slots);
                    a.persist();
                },
                cx,
            );
            setting_row(t(loc, def.label_key), t(loc, def.desc_key), sw, false, p)
        })
        .collect();

    let mut surface_rows: Vec<AnyElement> = LAYOUT_SLOT_DEFS
        .into_iter()
        .map(|def| {
            let toggle = def.toggle;
            let sw = toggle_switch(
                format!("set-sl-{}", def.id_suffix),
                (def.get)(slots),
                p,
                move |a, _| {
                    toggle(&mut a.session.slots);
                    a.sync_menubar();
                    a.persist();
                },
                cx,
            );
            setting_row(t(loc, def.label_key), t(loc, def.desc_key), sw, false, p)
        })
        .collect();

    let reset_btn = div()
        .id("set-reset-deck")
        .h(p.px(32.0))
        .px(p.px(14.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("repeat", 13.5 * p.m.zoom, p.subtle))
        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.reset_btn")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.reset_deck_safe();
            cx.notify();
        }))
        .into_any_element();

    surface_rows.push(setting_row(t(loc, "settings.reset_layout"), t(loc, "settings.reset_layout_desc"), reset_btn, true, p));

    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(appearance_card)
        .child(section_card(t(loc, "settings.sec.layout"), surface_rows, p))
        .child(section_card(t(loc, "settings.sec.home"), home_rows, p))
        .into_any_element()
}
