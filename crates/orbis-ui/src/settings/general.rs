use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{ColorMode, DeckThemeId, LayoutSlots, LocaleId};

type SlotDef = (&'static str, &'static str, &'static str, bool, fn(&mut LayoutSlots));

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
            segment_btn(format!("set-lang-{}", l.code()), locale_name(l), loc == l, p, move |a, _| {
                a.session.locale = l;
                a.persist();
            }, cx)
        })
        .collect();
    let lang_ctrl = segment_group(lang_items, p);

    let theme_cards = DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = app.session.theme == th;
            let preview = Palette::from_theme(th, mode);
            div()
                .id(("set-theme", idx))
                .flex_1()
                .min_w(px(140.0))
                .p(px(11.0))
                .rounded(px(10.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border_1()
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(px(9.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(div().size(px(14.0)).rounded(px(999.0)).bg(preview.accent).flex_shrink_0())
                .child(div().flex_1().min_w(px(0.0)).text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 13.5, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();

    let mut card_iter = theme_cards.into_iter();
    let row_one: Vec<AnyElement> = card_iter.by_ref().take(2).collect();
    let row_two: Vec<AnyElement> = card_iter.collect();

    let theme_row = div()
        .w_full()
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_size(px(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.theme_pack")))
                .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).child(t(loc, "settings.theme_pack_desc"))),
        )
        .child(div().flex().gap(px(10.0)).children(row_one))
        .child(div().flex().gap(px(10.0)).children(row_two))
        .into_any_element();

    let appearance_card = section_card(
        t(loc, "settings.sec.appearance"),
        vec![
            setting_row(t(loc, "settings.color_mode"), t(loc, "settings.color_mode_desc"), mode_ctrl, false, p),
            setting_row(t(loc, "settings.language"), t(loc, "settings.language_desc"), lang_ctrl, false, p),
            theme_row,
        ],
        p,
    );

    let slot_defs: [SlotDef; 7] = [
        ("set-sl-side", "modal.slot_sidebar", "settings.slot_sidebar_desc", slots.show_sidebar, |s| s.show_sidebar = !s.show_sidebar),
        ("set-sl-blur", "modal.slot_sidebar_blur", "settings.slot_sidebar_blur_desc", slots.sidebar_blur, |s| s.sidebar_blur = !s.sidebar_blur),
        ("set-sl-menubar", "modal.slot_menubar", "settings.slot_menubar_desc", slots.show_menubar_marquee, |s| s.show_menubar_marquee = !s.show_menubar_marquee),
        ("set-sl-vu", "modal.slot_vu", "settings.slot_vu_desc", slots.show_vu_strip, |s| s.show_vu_strip = !s.show_vu_strip),
        ("set-sl-hero", "modal.slot_hero", "settings.slot_hero_desc", slots.show_hero, |s| s.show_hero = !s.show_hero),
        ("set-sl-shelf", "modal.slot_shelf", "settings.slot_shelf_desc", slots.show_shelf, |s| s.show_shelf = !s.show_shelf),
        ("set-sl-next", "modal.slot_up_next", "settings.slot_next_desc", slots.show_up_next, |s| s.show_up_next = !s.show_up_next),
    ];

    let mut surface_rows: Vec<AnyElement> = slot_defs
        .into_iter()
        .map(|(id, lbl, desc, on, toggle)| {
            let sw = toggle_switch(id, on, p, move |a, _| {
                toggle(&mut a.session.slots);
                a.sync_menubar();
                a.persist();
            }, cx);
            setting_row(t(loc, lbl), t(loc, desc), sw, false, p)
        })
        .collect();

    let reset_btn = div()
        .id("set-reset-deck")
        .h(px(32.0))
        .px(px(14.0))
        .rounded(px(999.0))
        .border_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("repeat", 13.5, p.subtle))
        .child(div().text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.reset_btn")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.reset_deck_safe();
            cx.notify();
        }))
        .into_any_element();

    surface_rows.push(setting_row(t(loc, "settings.reset_layout"), t(loc, "settings.reset_layout_desc"), reset_btn, true, p));

    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(appearance_card)
        .child(section_card(t(loc, "settings.sec.layout"), surface_rows, p))
        .into_any_element()
}
