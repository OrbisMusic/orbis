mod slots;
pub use slots::{HOME_MODULE_DEFS, LAYOUT_SLOT_DEFS};

use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{ColorMode, DeckThemeId};

/// Theme Pack row (accent palette + surface tone); lives in Settings → Look & Feel.
pub(super) fn render_theme_pack_row(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
                    this.invalidate(crate::region_views::Dirty::All, cx);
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

pub fn render_general_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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

    let lang_items = crate::i18n::available_locales()
        .iter()
        .copied()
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
            this.invalidate(crate::region_views::Dirty::All, cx);
        }))
        .into_any_element();

    let cur_shelf_rows = slots.clamped_shelf_rows();
    let shelf_rows_ctrl = segment_group(
        [1u8, 2, 3, 4]
            .into_iter()
            .map(|r| {
                segment_btn(
                    format!("set-shelf-rows-{r}"),
                    r.to_string(),
                    cur_shelf_rows == r as usize,
                    p,
                    move |a, _| {
                        a.session.slots.shelf_rows = r;
                        a.persist();
                    },
                    cx,
                )
            })
            .collect(),
        p,
    );
    surface_rows.push(setting_row(t(loc, "settings.shelf_rows"), t(loc, "settings.shelf_rows_desc"), shelf_rows_ctrl, false, p));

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
