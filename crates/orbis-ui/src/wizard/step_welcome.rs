use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{ColorMode, DeckThemeId};

pub(super) fn render_welcome_step(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mode = app.session.color_mode;

    let lang_pills = crate::i18n::available_locales().iter().copied().map(|l| {
        let active = loc == l;
        div()
            .id(gpui::SharedString::from(format!("wiz-lang-{}", l.code())))
            .px(p.px(14.0))
            .py(p.px(8.0))
            .rounded(p.r(10.0))
            .bg(if active { p.accent } else { p.canvas })
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .text_size(p.text(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { p.accent_ink } else { p.ink })
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(locale_name(l))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.wizard.touch();
                this.set_locale(l, cx);
                this.invalidate(Dirty::All, cx);
            }))
    });

    let mode_pills = [(ColorMode::Dark, "settings.dark"), (ColorMode::Light, "settings.light")].into_iter().map(|(m, key)| {
        let active = mode == m;
        div()
            .id(("wiz-mode", m as usize))
            .px(p.px(14.0))
            .py(p.px(8.0))
            .rounded(p.r(10.0))
            .bg(if active { p.active_bg } else { p.canvas })
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .text_size(p.text(13.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active { p.accent } else { p.ink })
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(t(loc, key))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.wizard.touch();
                this.set_color_mode(m);
                this.invalidate(Dirty::All, cx);
            }))
    });

    let theme_cards: Vec<AnyElement> = DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = app.session.theme == th;
            let tp = Palette::from_theme(th, mode);
            div()
                .id(("wiz-theme", idx))
                .flex_1()
                .min_w(p.px(0.0))
                .p(p.px(12.0))
                .rounded(p.r(12.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(3.0))
                        .flex_shrink_0()
                        .child(div().size(p.px(12.0)).rounded(p.r(999.0)).bg(tp.accent))
                        .child(div().size(p.px(10.0)).rounded(p.r(999.0)).bg(tp.primary_btn)),
                )
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 13.0 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wizard.touch();
                    this.session.theme = th;
                    this.persist();
                    this.invalidate(Dirty::All, cx);
                }))
                .into_any_element()
        })
        .collect();

    let mut theme_rows = Vec::new();
    let mut iter = theme_cards.into_iter();
    loop {
        let row: Vec<AnyElement> = iter.by_ref().take(3).collect();
        if row.is_empty() {
            break;
        }
        let pad = 3 - row.len();
        theme_rows.push(
            div()
                .w_full()
                .flex()
                .gap(p.px(10.0))
                .children(row)
                .children((0..pad).map(|_| div().flex_1().min_w(p.px(0.0)).into_any_element()))
                .into_any_element(),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(26.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "wizard.welcome.title")))
                .child(div().text_size(p.text(14.0)).line_height(p.px(21.0)).text_color(p.muted).child(t(loc, "wizard.welcome.subtitle"))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(p.px(8.0))
                        .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.welcome.lang")))
                        .child(div().flex().items_center().gap(p.px(8.0)).children(lang_pills)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(p.px(8.0))
                        .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.welcome.mode")))
                        .child(div().flex().items_center().gap(p.px(8.0)).children(mode_pills)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.welcome.theme")))
                .child(div().w_full().flex().flex_col().gap(p.px(10.0)).children(theme_rows)),
        )
        .into_any_element()
}
