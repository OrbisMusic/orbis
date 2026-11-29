use super::state::{FavoritesTab, format_total_duration};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::Track;
use std::collections::HashSet;

pub fn render_favorites_header(
    app: &OrbisApp,
    visible_ids: Vec<String>,
    total_tracks: usize,
    total_mixes: usize,
    total_secs: f64,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let ids_shuf = visible_ids.clone();
    let can_play = !visible_ids.is_empty();
    let tr_n = total_tracks.to_string();
    let mix_n = total_mixes.to_string();
    let dur = format_total_duration(total_secs);
    let summary = if total_tracks == 0 && total_mixes == 0 {
        t(loc, "favs.empty_summary").to_string()
    } else if total_mixes > 0 {
        format!("{} · {} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]), tf(loc, "favs.mixes_count", &[("n", &mix_n)]))
    } else {
        format!("{} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]))
    };

    let split_play = div()
        .h(p.px(38.0)).rounded(p.r(999.0)).bg(p.primary_btn).overflow_hidden()
        .flex().items_center().opacity(if can_play { 1.0 } else { 0.45 })
        .child(
            div()
                .id("favs-play-all")
                .h_full().pl(p.px(18.0)).pr(p.px(14.0)).flex().items_center().gap(p.px(8.0)).cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(t(loc, "hero.play")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids.is_empty() {
                        this.start_queue(visible_ids.clone(), 0, t(this.session.locale, "nav.favorites"), None);
                        cx.notify();
                    }
                })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id("favs-shuffle-all")
                .h_full().pl(p.px(11.0)).pr(p.px(14.0)).flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !ids_shuf.is_empty() {
                        this.start_shuffled_queue(ids_shuf.clone(), t(this.session.locale, "nav.favorites"), None);
                        cx.notify();
                    }
                })),
        );

    div()
        .mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(16.0))
        .flex().flex_wrap().items_center().justify_between().gap(p.px(12.0))
        .child(
            div().flex().items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.favorites")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(summary)),
        )
        .child(split_play)
        .into_any_element()
}

pub fn render_favorites_collage(app: &OrbisApp, all_fav_tracks: &[&Track], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mut seen_albums = HashSet::new();
    let tiles: Vec<&Track> = all_fav_tracks.iter().copied().filter(|tr| seen_albums.insert(tr.cluster_key())).take(4).collect();
    let lossless_n = all_fav_tracks.iter().filter(|t| !t.is_lossy).count();
    let hires_n = all_fav_tracks.iter().filter(|t| t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000).count();

    let mut seen_artists = HashSet::new();
    let artists: Vec<&str> = all_fav_tracks
        .iter()
        .map(|t| t.artist.as_str())
        .filter(|a| !a.is_empty() && seen_artists.insert(a.to_lowercase()))
        .take(4)
        .collect();
    let featuring = if artists.is_empty() { t(loc, "favs.vault_subtitle").to_string() } else { tf(loc, "favs.featuring", &[("artists", &artists.join(", "))]) };

    let mosaic = if tiles.len() >= 4 {
        let cell = |tr: &Track| div().size(p.px(39.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 16.0, p.r(6.0)));
        div().size(p.px(82.0)).rounded(p.r(11.0)).overflow_hidden().flex_shrink_0().flex().flex_col().gap(p.px(4.0))
            .child(div().flex().gap(p.px(4.0)).child(cell(tiles[0])).child(cell(tiles[1])))
            .child(div().flex().gap(p.px(4.0)).child(cell(tiles[2])).child(cell(tiles[3])))
    } else if let Some(first) = tiles.first() {
        div().size(p.px(82.0)).rounded(p.r(11.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_cover_fill(first.cover_path.as_deref(), &first.id, 34.0, p.r(11.0)))
    } else {
        div().size(p.px(82.0)).rounded(p.r(11.0)).bg(p.active_glass).border(p.bw()).border_color(p.badge_border).flex_shrink_0().flex().items_center().justify_center().child(icon_svg("heart-fill", 30.0 * p.m.zoom, p.accent))
    };

    let has_tracks = !all_fav_tracks.is_empty();
    let badge_pill = |label: String| {
        div().px(p.px(8.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
            .text_size(p.text(10.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(label)
    };
    let action_pill = |id: &'static str, ico: &'static str, label: &'static str, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        div().id(id).h(p.px(32.0)).px(p.px(12.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
            .on_click(cx.listener(move |this, _, _, cx| { on_press(this); cx.notify(); }))
    };

    div()
        .w_full().mb(p.px(18.0)).p(p.px(16.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex().flex_wrap().items_center().justify_between().gap(p.px(16.0))
        .child(
            div().flex_1().min_w(p.px(220.0)).flex().items_center().gap(p.px(16.0))
                .child(mosaic)
                .child(
                    div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0))
                        .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "favs.vault_title")))
                        .child(div().text_size(p.text(12.6)).text_color(p.subtle).truncate().child(featuring))
                        .child(
                            div().flex().flex_wrap().items_center().gap(p.px(6.0))
                                .when(lossless_n > 0, |el| el.child(badge_pill(format!("{lossless_n} {}", t(loc, "tracks.focus_lossless")))))
                                .when(hires_n > 0, |el| el.child(badge_pill(format!("{hires_n} {}", t(loc, "tracks.focus_hires"))))),
                        ),
                ),
        )
        .when(has_tracks, |el| {
            el.child(
                div().flex_shrink_0().flex().flex_wrap().items_center().gap(p.px(8.0))
                    .child(action_pill("favs-queue-all", "list-music", t(loc, "favs.queue_all"), OrbisApp::queue_all_favorites, cx))
                    .child(action_pill("favs-save-playlist", "plus", t(loc, "favs.save_playlist"), OrbisApp::save_favorites_as_playlist, cx)),
            )
        })
        .into_any_element()
}

pub fn render_favorites_toolbar(
    app: &OrbisApp,
    counts: (usize, usize, usize),
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let (tr_n, alb_n, mix_n) = counts;

    let tab_btn = |id: &'static str, label: &'static str, badge: Option<usize>, tab: FavoritesTab, cx: &mut Context<OrbisApp>| {
        let active = st.tab == tab;
        div()
            .id(id)
            .h(p.px(27.0)).px(p.px(11.0)).rounded(p.r(999.0))
            .flex().items_center().gap(p.px(5.0)).cursor_pointer()
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border(p.bw()).border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(div().text_size(p.text(12.2)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(if active { p.ink } else { p.muted }).child(label))
            .when_some(badge, |el, n| el.child(div().text_size(p.text(10.8)).text_color(if active { p.accent } else { p.muted }).child(n.to_string())))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.favorites_view.tab = tab;
                this.favorites_view.filter_active = false;
                cx.notify();
            }))
    };

    let filter_w = (app.layout.content_w - 40.0).clamp(140.0, 224.0);
    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("favs-filter-box")
            .w(p.px(filter_w)).h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden()
                    .child(div().text_size(p.text(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "favs.filter_placeholder").into() } else { st.filter.clone() }))
                    .when(st.filter_active, |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div().id("favs-filter-clear").size(p.px(18.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.favorites_view.clear_filter(); cx.notify(); })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.favorites_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div()
            .id("favs-filter-btn")
            .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(6.0))
            .cursor_pointer().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted)).child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.favorites_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    };

    div()
        .w_full().mb(p.px(18.0)).flex().flex_wrap().items_center().justify_between().gap(p.px(10.0))
        .child(
            div().p(p.px(2.5)).rounded(p.r(999.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                .flex().flex_wrap().items_center().gap(p.px(2.0))
                .child(tab_btn("fav-tab-all", t(loc, "favs.tab_all"), None, FavoritesTab::All, cx))
                .child(tab_btn("fav-tab-tracks", t(loc, "nav.tracks"), Some(tr_n), FavoritesTab::Tracks, cx))
                .child(tab_btn("fav-tab-albums", t(loc, "nav.albums"), Some(alb_n), FavoritesTab::Albums, cx))
                .child(tab_btn("fav-tab-mixes", t(loc, "favs.tab_mixes"), Some(mix_n), FavoritesTab::Mixes, cx)),
        )
        .child(
            div().flex().flex_wrap().items_center().gap(p.px(8.0))
                .when(matches!(st.tab, FavoritesTab::All | FavoritesTab::Tracks), |el| {
                    el.child(
                        div()
                            .id("favs-sort-btn")
                            .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                            .cursor_pointer().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                            .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
                            .on_click(cx.listener(|this, _, _, cx| { this.favorites_view.sort = this.favorites_view.sort.next(); cx.notify(); })),
                    )
                })
                .child(filter_el),
        )
        .into_any_element()
}
