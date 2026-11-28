use super::state::ListenLaterFilterKind;
use crate::assets::icon_svg;
use crate::cover::{render_cover_fill, render_cover_fill_corners};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, linear_color_stop, linear_gradient,
    Corners, prelude::*, px, rgba,
};
use std::collections::HashSet;

pub fn render_listen_later_hero(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 112.0 } else { 138.0 };
    let all_ids = app.all_listen_later_track_ids();
    let has_playable = !all_ids.is_empty();

    let mut seen_covers = HashSet::new();
    let mut covers = Vec::new();
    for id in &all_ids {
        if let Some(tr) = app.track_by_id(id) {
            let key = tr.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| tr.id.clone());
            if seen_covers.insert(key) {
                covers.push(tr);
                if covers.len() == 4 { break; }
            }
        }
    }

    let artwork = if covers.len() >= 4 {
        // Each tile rounds only its own outer corner, so the 2x2 grid reads as one rounded cover.
        let cell = |idx: usize| {
            let tr = covers[idx];
            let (r, z) = (p.r(12.0), px(0.0));
            let radii = match idx {
                0 => Corners { top_left: r, top_right: z, bottom_right: z, bottom_left: z },
                1 => Corners { top_left: z, top_right: r, bottom_right: z, bottom_left: z },
                2 => Corners { top_left: z, top_right: z, bottom_right: z, bottom_left: r },
                _ => Corners { top_left: z, top_right: z, bottom_right: r, bottom_left: z },
            };
            div().flex_1().h_full().child(render_cover_fill_corners(tr.cover_path.as_deref(), &tr.id, 26.0, radii))
        };
        div()
            .relative().size(p.px(cover_sz)).rounded(p.r(12.0)).overflow_hidden().bg(p.card).flex_shrink_0()
            .flex().flex_col()
            .child(div().flex_1().w_full().flex().child(cell(0)).child(cell(1)))
            .child(div().flex_1().w_full().flex().child(cell(2)).child(cell(3)))
            .child(div().absolute().inset_0().rounded(p.r(12.0)).border(p.bw()).border_color(rgba(0xffffff1c)))
            .into_any_element()
    } else if let Some(&lead) = covers.first() {
        div()
            .relative().size(p.px(cover_sz)).rounded(p.r(12.0)).overflow_hidden().bg(p.card).flex_shrink_0()
            .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 54.0, p.r(12.0)))
            .child(div().absolute().inset_0().rounded(p.r(12.0)).border(p.bw()).border_color(rgba(0xffffff1c)))
            .into_any_element()
    } else {
        let disc_sz = cover_sz * 0.56;
        let hole_sz = cover_sz * 0.16;
        div()
            .size(p.px(cover_sz)).rounded(p.r(12.0)).bg(p.canvas).border(p.bw()).border_color(p.edge).flex_shrink_0()
            .flex().items_center().justify_center()
            .child(
                div()
                    .size(p.px(disc_sz)).rounded(p.r(999.0)).bg(p.active_glass).border(p.bw()).border_color(p.badge_border)
                    .flex().items_center().justify_center()
                    .child(div().size(p.px(hole_sz)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)),
            )
            .into_any_element()
    };

    div()
        .mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(16.0))
        .w_full().p(p.px(if stacked { 16.0 } else { 22.0 })).rounded(p.r(14.0))
        .border(p.bw()).border_color(p.edge)
        .bg(linear_gradient(125.0, linear_color_stop(p.active_glass, 0.0), linear_color_stop(p.card, 1.0)))
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(14.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(artwork)
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).w_full().flex().flex_col().gap(p.px(8.0))
                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "later.badge")))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(p.text(if stacked { 26.0 } else { 34.0 })).line_height(p.px(if stacked { 30.0 } else { 38.0 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "later.title")))
                        .child(div().text_size(p.text(if stacked { 26.0 } else { 34.0 })).line_height(p.px(if stacked { 30.0 } else { 38.0 })).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(div().text_size(p.text(13.0)).text_color(p.subtle).child(t(loc, "later.empty_title")))
                .when(has_playable, |el| {
                    el.child(
                        div().mt(p.px(4.0)).flex().flex_wrap().items_center().gap(p.px(10.0))
                            .child(
                                div().id("later-play-all").h(p.px(36.0)).px(p.px(16.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                    .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                                    .child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink))
                                    .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play")))
                                    .on_click(cx.listener(|this, _, _, cx| { this.play_all_listen_later(false); cx.notify(); })),
                            )
                            .child(
                                div().id("later-shuffle-all").h(p.px(36.0)).px(p.px(14.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                    .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                    .child(icon_svg("shuffle", 13.0 * p.m.zoom, p.ink))
                                    .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                    .on_click(cx.listener(|this, _, _, cx| { this.play_all_listen_later(true); cx.notify(); })),
                            ),
                    )
                }),
        )
        .into_any_element()
}

pub fn render_listen_later_toolbar(
    app: &OrbisApp,
    total: usize,
    shown: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.listen_later_view;
    let count_text = if total == 0 {
        t(loc, "later.no_items").to_string()
    } else if shown != total {
        let (s, tot) = (shown.to_string(), total.to_string());
        tf(loc, "later.filtered_items", &[("shown", &s), ("total", &tot)])
    } else if total == 1 {
        t(loc, "later.one_item").to_string()
    } else {
        let n = total.to_string();
        tf(loc, "later.many_items", &[("n", &n)])
    };

    let kind_pill = |id: &'static str, label: &'static str, kind: ListenLaterFilterKind, cx: &mut Context<OrbisApp>| {
        let active = st.kind_filter == kind;
        div()
            .id(id).h(p.px(25.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .flex().items_center().cursor_pointer()
            .text_size(p.text(11.8))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if active { p.ink } else { p.muted })
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border(p.bw()).border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| { this.listen_later_view.kind_filter = kind; cx.notify(); }))
    };

    let filter_w = (app.layout.content_w - 220.0).clamp(140.0, 210.0);
    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("later-filter-box").w(p.px(filter_w)).h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden()
                    .child(div().text_size(p.text(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "later.filter_placeholder").to_string() } else { st.filter.clone() }))
                    .when(st.filter_active, |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div().id("later-filter-clear").size(p.px(18.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.listen_later_view.clear_filter(); cx.notify(); })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.listen_later_view.close_menus(); this.listen_later_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div()
            .id("later-filter-btn").h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0))
            .flex().items_center().gap(p.px(6.0)).cursor_pointer()
            .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.listen_later_view.close_menus(); this.listen_later_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    };

    let menu_item = |id: &'static str, icon: &'static str, label: &'static str, danger: bool, action: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        div()
            .id(id).h(p.px(32.0)).px(p.px(10.0)).rounded(p.r(7.0))
            .flex().items_center().gap(p.px(9.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(icon, 13.5 * p.m.zoom, if danger { p.accent } else { p.subtle }))
            .child(div().text_size(p.text(12.4)).text_color(if danger { p.accent } else { p.ink }).child(label))
            .on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); action(this); cx.notify(); }))
    };

    let menu_open = st.header_menu_open;
    let menu_btn = div()
        .relative()
        .child(
            div()
                .id("later-menu-btn").size(p.px(30.0)).rounded(p.r(8.0))
                .bg(if menu_open { p.active_glass } else { rgba(0x00000000) })
                .flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if menu_open { p.ink } else { p.subtle }))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.listen_later_view.header_menu_open = !this.listen_later_view.header_menu_open;
                    cx.notify();
                })),
        )
        .when(menu_open, |el| {
            let pop = div()
                .id("later-header-popover")
                .absolute().top(p.px(34.0)).right_0().w(p.px(210.0)).p(p.px(5.0)).rounded(p.r(10.0))
                .bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
                .flex().flex_col().gap(p.px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(menu_item("later-m-play", "play-fill", t(loc, "hero.play"), false, |this| this.play_all_listen_later(false), cx))
                .child(menu_item("later-m-shuf", "shuffle", t(loc, "genres.shuffle"), false, |this| this.play_all_listen_later(true), cx))
                .child(menu_item("later-m-q", "list-music", t(loc, "tracks.add_all_queue"), false, |this| { let ids = this.all_listen_later_track_ids(); this.enqueue_listen_later_ids(ids); this.listen_later_view.close_menus(); }, cx))
                .child(menu_item("later-m-pl", "plus", t(loc, "later.save_playlist"), false, |this| this.save_listen_later_as_playlist(), cx))
                .child(div().my(p.px(3.0)).h(p.px(1.0)).w_full().bg(p.edge))
                .child(menu_item("later-m-clear", "trash-2", t(loc, "later.clear_all"), true, |this| this.clear_listen_later(), cx));
            el.child(deferred(pop).with_priority(3))
        });

    div()
        .w_full().mb(p.px(14.0)).pb(p.px(10.0)).border_b(p.bw()).border_color(p.edge)
        .flex().flex_wrap().items_center().justify_between().gap(p.px(12.0))
        .child(
            div().flex().flex_wrap().items_center().gap(p.px(10.0))
                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(count_text))
                .when(total > 0, |el| {
                    el.child(
                        div().p(p.px(2.0)).rounded(p.r(999.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                            .flex().items_center().gap(p.px(2.0))
                            .child(kind_pill("later-k-all", t(loc, "genres.scope_all"), ListenLaterFilterKind::All, cx))
                            .child(kind_pill("later-k-tr", t(loc, "nav.tracks"), ListenLaterFilterKind::Track, cx))
                            .child(kind_pill("later-k-alb", t(loc, "nav.albums"), ListenLaterFilterKind::Album, cx))
                            .child(kind_pill("later-k-art", t(loc, "later.kind_artists"), ListenLaterFilterKind::Artist, cx)),
                    )
                }),
        )
        .child(div().flex().items_center().gap(p.px(6.0)).child(filter_el).child(menu_btn))
        .into_any_element()
}
