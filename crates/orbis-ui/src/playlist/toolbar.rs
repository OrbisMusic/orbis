use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};

pub(super) fn render_playlist_toolbar(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let filter_w = (app.layout.content_w - 160.0).clamp(150.0, 224.0);

    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("pl-filter-box")
            .w(p.px(filter_w))
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if st.filter_active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg(
                "search",
                13.0 * z,
                if st.filter_active { p.accent } else { p.muted },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .text_color(if st.filter.is_empty() { p.muted } else { p.ink })
                            .truncate()
                            .child(if st.filter.is_empty() {
                                t(loc, "tracks.filter_placeholder").to_string()
                            } else {
                                st.filter.clone()
                            }),
                    )
                    .when(st.filter_active, |el| {
                        el.child(
                            div()
                                .ml(p.px(1.0))
                                .w(p.px(1.5))
                                .h(p.px(13.0))
                                .bg(p.accent)
                                .flex_shrink_0(),
                        )
                    }),
            )
            .child(
                div()
                    .id("pl-filter-clear")
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * z, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.playlist_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.playlist_view.add_drawer_open = false;
                this.playlist_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    } else {
        div()
            .id("pl-filter-btn")
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .text_size(p.text(12.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * z, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.playlist_view.add_drawer_open = false;
                this.playlist_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    };

    div()
        .w_full()
        .mb(p.px(10.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .id("pl-sort-btn")
                .h(p.px(30.0))
                .px(p.px(10.0))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.subtle)
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .child(t(loc, st.sort.label_key()))
                .child(icon_svg("chevron-down", 13.0 * z, p.muted))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playlist_view.sort = this.playlist_view.sort.next();
                    cx.notify();
                })),
        )
        .child(filter_el)
        .into_any_element()
}

pub(super) fn render_empty_state(
    has_songs: bool,
    p: Palette,
    app: &OrbisApp,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let title = t(
        loc,
        if has_songs {
            "playlist.empty_filtered"
        } else {
            "playlist.empty_title"
        },
    );
    let btn_lbl = t(
        loc,
        if has_songs {
            "tracks.clear_filters"
        } else {
            "playlist.add_tracks"
        },
    );
    div()
        .w_full()
        .py(p.px(56.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(10.0))
        .child(icon_svg("list-music", 30.0 * z, p.muted))
        .child(
            div()
                .text_size(p.text(15.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.ink)
                .child(title),
        )
        .when(!has_songs, |el| {
            el.child(
                div()
                    .text_size(p.text(13.0))
                    .text_color(p.muted)
                    .child(t(loc, "playlist.empty_desc")),
            )
        })
        .child(
            div()
                .id("pl-empty-cta")
                .mt(p.px(6.0))
                .h(p.px(34.0))
                .px(p.px(16.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .when(!has_songs, |el| {
                    el.child(icon_svg("plus", 13.5 * z, p.primary_ink))
                })
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_songs {
                        this.playlist_view.clear_filter();
                    } else {
                        this.playlist_view.add_drawer_open = true;
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
