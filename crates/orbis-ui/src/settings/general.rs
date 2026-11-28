pub use super::layout_slots::LAYOUT_SLOT_DEFS;
use super::layout_slots::render_layout_card;
use super::{section_card, segment_btn, segment_group, setting_row};
use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{ColorMode, DeckThemeId, LocaleId};

pub fn render_general_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mode = app.session.color_mode;

    let mode_ctrl = segment_group(
        vec![
            segment_btn(
                "set-mode-dark",
                t(loc, "settings.dark"),
                mode == ColorMode::Dark,
                p,
                |a, _| a.set_color_mode(ColorMode::Dark),
                cx,
            ),
            segment_btn(
                "set-mode-light",
                t(loc, "settings.light"),
                mode == ColorMode::Light,
                p,
                |a, _| a.set_color_mode(ColorMode::Light),
                cx,
            ),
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
                move |a, _| {
                    a.session.locale = l;
                    a.persist();
                },
                cx,
            )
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
                .child(
                    div()
                        .size(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(preview.accent)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .truncate()
                        .child(th.name()),
                )
                .when(active, |el| {
                    el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();

    let theme_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "settings.theme_pack")),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .child(t(loc, "settings.theme_pack_desc")),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .children(theme_cards),
        )
        .into_any_element();

    let appearance_card = section_card(
        t(loc, "settings.sec.appearance"),
        vec![
            setting_row(
                t(loc, "settings.color_mode"),
                t(loc, "settings.color_mode_desc"),
                mode_ctrl,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.language"),
                t(loc, "settings.language_desc"),
                lang_ctrl,
                false,
                p,
            ),
            theme_row,
        ],
        p,
    );

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(appearance_card)
        .child(render_layout_card(app, p, cx))
        .into_any_element()
}
