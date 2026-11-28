use super::super::state::FavoritesTab;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub fn render_favorites_toolbar(
    app: &OrbisApp,
    counts: (usize, usize, usize),
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let (tr_n, alb_n, mix_n) = counts;

    let tab_btn = |id: &'static str,
                   label: &'static str,
                   badge: Option<usize>,
                   tab: FavoritesTab,
                   cx: &mut Context<OrbisApp>| {
        let active = st.tab == tab;
        div()
            .id(id)
            .h(p.px(27.0))
            .px(p.px(11.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .bg(if active {
                p.active_glass
            } else {
                rgba(0x00000000)
            })
            .border(p.bw())
            .border_color(if active {
                p.badge_border
            } else {
                rgba(0x00000000)
            })
            .hover(|s| s.text_color(p.ink))
            .child(
                div()
                    .text_size(p.text(12.2))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { p.ink } else { p.muted })
                    .child(label),
            )
            .when_some(badge, |el, n| {
                el.child(
                    div()
                        .text_size(p.text(10.8))
                        .text_color(if active { p.accent } else { p.muted })
                        .child(n.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.favorites_view.tab = tab;
                this.favorites_view.filter_active = false;
                cx.notify();
            }))
    };

    let filter_el = super::filter::render_filter_el(app, p, cx);

    div()
        .w_full()
        .mb(p.px(18.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .p(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(2.0))
                .child(tab_btn(
                    "fav-tab-all",
                    t(loc, "favs.tab_all"),
                    None,
                    FavoritesTab::All,
                    cx,
                ))
                .child(tab_btn(
                    "fav-tab-tracks",
                    t(loc, "nav.tracks"),
                    Some(tr_n),
                    FavoritesTab::Tracks,
                    cx,
                ))
                .child(tab_btn(
                    "fav-tab-albums",
                    t(loc, "nav.albums"),
                    Some(alb_n),
                    FavoritesTab::Albums,
                    cx,
                ))
                .child(tab_btn(
                    "fav-tab-mixes",
                    t(loc, "favs.tab_mixes"),
                    Some(mix_n),
                    FavoritesTab::Mixes,
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(8.0))
                .when(
                    matches!(st.tab, FavoritesTab::All | FavoritesTab::Tracks),
                    |el| {
                        el.child(
                            div()
                                .id("favs-sort-btn")
                                .h(p.px(30.0))
                                .px(p.px(10.0))
                                .rounded(p.r(8.0))
                                .flex()
                                .items_center()
                                .gap(p.px(5.0))
                                .cursor_pointer()
                                .text_size(p.text(12.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.subtle)
                                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                .child(t(loc, st.sort.label_key()))
                                .child(icon_svg("chevron-down", 13.0 * z, p.muted))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.favorites_view.sort = this.favorites_view.sort.next();
                                    cx.notify();
                                })),
                        )
                    },
                )
                .child(filter_el),
        )
        .into_any_element()
}
