mod header;
mod ops;
mod picker;
mod rows;
pub mod state;

pub use state::PlaylistViewState;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use header::render_playlist_hero;
use picker::render_add_tracks_panel;
use rows::{render_playlist_row, render_playlist_table_header};
use state::resolve_playlist_rows;
use std::collections::HashSet;

pub fn render_playlist_page(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key).cloned() else {
        return div().into_any_element();
    };
    let all_songs: Vec<_> = pl.songs.iter().filter_map(|id| app.track_by_id(id)).collect();
    let visible = resolve_playlist_rows(&pl.songs, app.playlist_view.sort, &app.playlist_view.filter, &app.session.ratings, |id| app.track_by_id(id));
    let cur_id = app.current_track().map(|tr| tr.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let liked_set: HashSet<&str> = app.session.liked.iter().map(String::as_str).collect();
    let has_menu = app.playlist_view.has_open_menu();

    let mut row_els = Vec::with_capacity(visible.len());
    for (display_idx, (song_idx, tr)) in visible.iter().enumerate() {
        let is_cur = tr.id == cur_id;
        let liked = liked_set.contains(tr.id.as_str());
        row_els.push(render_playlist_row(&pl, *song_idx, display_idx + 1, tr, is_cur, is_cur && is_live, liked, app, p, cx));
    }

    let backdrop = div()
        .id("pl-popover-backdrop")
        .absolute().inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.playlist_view.close_menus();
            cx.notify();
        }));

    div()
        .id("playlist-detail-page")
        .relative().w_full().pb(p.px(40.0)).flex().flex_col()
        .child(render_playlist_hero(app, &pl, &all_songs, p, cx))
        .when(app.playlist_view.add_drawer_open, |el| el.child(render_add_tracks_panel(app, &pl, p, cx)))
        .when(!all_songs.is_empty(), |el| el.child(render_playlist_toolbar(app, p, cx)))
        .when(!all_songs.is_empty(), |el| el.child(render_playlist_table_header(app, p)))
        .when(row_els.is_empty(), |el| el.child(render_empty_state(!all_songs.is_empty(), p, app, cx)))
        .when(!row_els.is_empty(), |el| el.child(div().w_full().flex().flex_col().children(row_els)))
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn render_playlist_toolbar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let filter_w = (app.layout.content_w - 160.0).clamp(150.0, 224.0);

    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("pl-filter-box")
            .w(p.px(filter_w)).h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden()
                    .child(div().text_size(p.text(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "tracks.filter_placeholder").to_string() } else { st.filter.clone() }))
                    .when(st.filter_active, |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div().id("pl-filter-clear").size(p.px(18.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.playlist_view.clear_filter(); cx.notify(); })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.playlist_view.add_drawer_open = false; this.playlist_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div()
            .id("pl-filter-btn")
            .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(6.0))
            .cursor_pointer().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted)).child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.playlist_view.add_drawer_open = false; this.playlist_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    };

    div()
        .w_full().mb(p.px(10.0)).flex().flex_wrap().items_center().justify_between().gap(p.px(10.0))
        .child(
            div()
                .id("pl-sort-btn")
                .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                .cursor_pointer().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .child(t(loc, st.sort.label_key())).child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(|this, _, _, cx| { this.playlist_view.sort = this.playlist_view.sort.next(); cx.notify(); })),
        )
        .child(filter_el)
        .into_any_element()
}

fn render_empty_state(has_songs: bool, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let title = t(loc, if has_songs { "playlist.empty_filtered" } else { "playlist.empty_title" });
    let btn_lbl = t(loc, if has_songs { "tracks.clear_filters" } else { "playlist.add_tracks" });
    div()
        .w_full().py(p.px(56.0)).flex().flex_col().items_center().gap(p.px(10.0))
        .child(icon_svg("list-music", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title))
        .when(!has_songs, |el| el.child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "playlist.empty_desc"))))
        .child(
            div()
                .id("pl-empty-cta")
                .mt(p.px(6.0)).h(p.px(34.0)).px(p.px(16.0)).rounded(p.r(999.0))
                .bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().gap(p.px(6.0)).cursor_pointer()
                .text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD)
                .when(!has_songs, |el| el.child(icon_svg("plus", 13.5 * p.m.zoom, p.primary_ink)))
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
