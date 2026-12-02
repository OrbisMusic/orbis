use super::state::ListenLaterFilterKind;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::ListenLaterKind;
use std::collections::HashSet;

pub fn render_listen_later_hero(app: &OrbisApp, total: usize, shown: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let resolved = app.listen_later_resolved();
    let all_ids = &resolved.all;
    let has_playable = !all_ids.is_empty();

    let mut seen_covers = HashSet::new();
    let mut seen_artists = HashSet::new();
    let mut covers = Vec::new();
    let mut artists: Vec<&str> = Vec::new();
    for id in all_ids {
        if covers.len() == 4 && artists.len() == 4 {
            break;
        }
        if let Some(tr) = app.track_by_id(id) {
            let key = tr.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| tr.id.clone());
            if covers.len() < 4 && seen_covers.insert(key) {
                covers.push(tr);
            }
            if artists.len() < 4 && !tr.artist.is_empty() && seen_artists.insert(tr.artist.to_lowercase()) {
                artists.push(tr.artist.as_str());
            }
        }
    }
    let featuring = if artists.is_empty() { t(loc, "later.empty_suffix").to_string() } else { tf(loc, "favs.featuring", &[("artists", &artists.join(", "))]) };

    let mosaic = if covers.len() >= 4 {
        let cell = |tr: &orbis_types::Track| div().size(p.px(39.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).child(render_track_cover(tr, p.r(6.0)));
        div()
            .size(p.px(82.0))
            .rounded(p.r(11.0))
            .overflow_hidden()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(p.px(4.0))
            .child(div().flex().gap(p.px(4.0)).child(cell(covers[0])).child(cell(covers[1])))
            .child(div().flex().gap(p.px(4.0)).child(cell(covers[2])).child(cell(covers[3])))
    } else if let Some(first) = covers.first() {
        div().size(p.px(82.0)).rounded(p.r(11.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(first, p.r(11.0)))
    } else {
        div()
            .size(p.px(82.0))
            .rounded(p.r(11.0))
            .bg(p.active_glass)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("clock", 30.0 * p.m.zoom, p.accent))
    };

    let kind_n = |k: ListenLaterKind| app.session.listen_later.iter().filter(|i| i.kind == k).count();
    let badges: Vec<(usize, &'static str)> = [
        (kind_n(ListenLaterKind::Track), t(loc, "later.kind_track")),
        (kind_n(ListenLaterKind::Album), t(loc, "later.kind_album")),
        (kind_n(ListenLaterKind::Artist), t(loc, "later.kind_artist")),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .collect();
    let badge_pill = |label: String| {
        div()
            .px(p.px(8.0))
            .py(p.px(2.5))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .text_size(p.text(10.8))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(label)
    };
    let action_pill = |id: &'static str, ico: &'static str, label: &'static str, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .h(p.px(32.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    let title_row = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(16.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "later.title")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .child(
                    div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text(app, total, shown)),
                ),
        )
        .child(render_play_shuffle_pill(
            "later",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            has_playable,
            p,
            |this| this.play_all_listen_later(false),
            |this| this.play_all_listen_later(true),
            cx,
        ));

    let summary = div()
        .w_full()
        .mb(p.px(18.0))
        .p(p.px(16.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div().flex_1().min_w(p.px(220.0)).flex().items_center().gap(p.px(16.0)).child(mosaic).child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "later.empty_title")))
                    .child(div().text_size(p.text(12.6)).text_color(p.subtle).truncate().child(featuring))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(p.px(6.0))
                            .children(badges.into_iter().map(|(n, label)| badge_pill(format!("{n} {label}")))),
                    ),
            ),
        )
        .when(has_playable, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(action_pill(
                        "later-queue-all",
                        "list-music",
                        t(loc, "favs.queue_all"),
                        |this| {
                            let ids = this.all_listen_later_track_ids();
                            this.enqueue_listen_later_ids(ids);
                        },
                        cx,
                    ))
                    .child(action_pill("later-save-playlist", "plus", t(loc, "later.save_playlist"), OrbisApp::save_listen_later_as_playlist, cx)),
            )
        });

    div().w_full().flex().flex_col().child(title_row).child(summary).into_any_element()
}

pub fn render_listen_later_toolbar(app: &OrbisApp, total: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.listen_later_view;

    let kind_n = |k: ListenLaterKind| app.session.listen_later.iter().filter(|i| i.kind == k).count();
    let kind_pill = |id: &'static str, label: &'static str, kind: ListenLaterFilterKind, badge: Option<usize>, cx: &mut Context<OrbisApp>| {
        let active = st.kind_filter == kind;
        div()
            .id(id)
            .h(p.px(27.0))
            .px(p.px(11.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border(p.bw())
            .border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(
                div()
                    .text_size(p.text(12.2))
                    .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(if active { p.ink } else { p.muted })
                    .child(label),
            )
            .when_some(badge, |el, n| el.child(div().text_size(p.text(10.8)).text_color(if active { p.accent } else { p.muted }).child(n.to_string())))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.listen_later_view.kind_filter = kind;
                cx.notify();
            }))
    };

    let filter_w = (app.layout.content_w - 220.0).clamp(140.0, 210.0);
    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("later-filter-box")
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
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(crate::text_field::field_text(&st.filter, t(loc, "later.filter_placeholder"), st.filter_active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id("later-filter-clear")
                    .icon_tip(t(loc, "tip.clear_filter"), p)
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.listen_later_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    } else {
        div()
            .id("later-filter-btn")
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
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    };

    let menu_open = st.header_menu_open;
    let menu_btn = div()
        .relative()
        .child(menu_btn("later-menu-btn", 30.0, false, menu_open, p, cx, |this| this.listen_later_view.header_menu_open = true).icon_tip(t(loc, "tip.more"), p))
        .when(menu_open, |el| {
            let pop = menu_card("later-header-popover", p, cx)
                .child(menu_item("later-m-play", "play-fill", t(loc, "hero.play"), false, p, |this, _| this.play_all_listen_later(false), cx))
                .child(menu_item("later-m-shuf", "shuffle", t(loc, "genres.shuffle"), false, p, |this, _| this.play_all_listen_later(true), cx))
                .child(menu_item(
                    "later-m-q",
                    "list-music",
                    t(loc, "tracks.add_all_queue"),
                    false,
                    p,
                    |this, _| {
                        let ids = this.all_listen_later_track_ids();
                        this.enqueue_listen_later_ids(ids);
                        this.listen_later_view.close_menus();
                    },
                    cx,
                ))
                .child(menu_item("later-m-pl", "plus", t(loc, "later.save_playlist"), false, p, |this, _| this.save_listen_later_as_playlist(), cx))
                .child(menu_sep(p))
                .child(menu_item(
                    "later-m-clear",
                    "trash-2",
                    t(loc, "later.clear_all"),
                    true,
                    p,
                    |this, _| {
                        this.listen_later_view.close_menus();
                        this.modal = Some(ModalKind::Confirm(ConfirmAction::ClearListenLater))
                    },
                    cx,
                ));
            el.child(anchored_menu(30.0, pop, p))
        });

    div()
        .w_full()
        .mb(p.px(18.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(div().flex().flex_wrap().items_center().gap(p.px(10.0)).when(total > 0, |el| {
            el.child(
                div()
                    .p(p.px(2.5))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(2.0))
                    .child(kind_pill("later-k-all", t(loc, "genres.scope_all"), ListenLaterFilterKind::All, None, cx))
                    .child(kind_pill("later-k-tr", t(loc, "nav.tracks"), ListenLaterFilterKind::Track, Some(kind_n(ListenLaterKind::Track)), cx))
                    .child(kind_pill("later-k-alb", t(loc, "nav.albums"), ListenLaterFilterKind::Album, Some(kind_n(ListenLaterKind::Album)), cx))
                    .child(kind_pill("later-k-art", t(loc, "later.kind_artists"), ListenLaterFilterKind::Artist, Some(kind_n(ListenLaterKind::Artist)), cx)),
            )
        }))
        .child(div().flex().items_center().gap(p.px(6.0)).child(filter_el).child(menu_btn))
        .into_any_element()
}

fn count_text(app: &OrbisApp, total: usize, shown: usize) -> String {
    let loc = app.session.locale;
    if total == 0 {
        t(loc, "later.no_items").to_string()
    } else if shown != total {
        let (s, tot) = (shown.to_string(), total.to_string());
        tf(loc, "later.filtered_items", &[("shown", &s), ("total", &tot)])
    } else if total == 1 {
        t(loc, "later.one_item").to_string()
    } else {
        let n = total.to_string();
        tf(loc, "later.many_items", &[("n", &n)])
    }
}
