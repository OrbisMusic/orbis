mod header;
mod ops;
mod picker;
pub(crate) mod rows;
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
use crate::tracks::TableScope;
use crate::tracks::table_header::render_table_header;
use crate::tracks::table_row::render_track_table_row;
use state::resolve_playlist_rows;
use std::collections::HashSet;

pub fn render_playlist_page(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key).cloned() else {
        return div().into_any_element();
    };
    let all_songs: Vec<_> = pl.songs.iter().filter_map(|id| app.track_by_id(id)).collect();
    let visible = resolve_playlist_rows(&pl.songs, &app.playlist_table, &app.session.ratings, |id| app.track_by_id(id));
    let cur_id = app.current_track().map(|tr| tr.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let liked_set: HashSet<&str> = app.session.liked.iter().map(String::as_str).collect();
    let has_menu = app.playlist_view.has_open_menu() || app.playlist_table.popover.is_some();

    // Same table as the Tracks page (sort, column search, columns, hover bar); `#` is the playlist's own order.
    let row_els: Vec<AnyElement> = visible
        .iter()
        .enumerate()
        .map(|(n, &(slot, tr))| {
            let is_cur = tr.id == cur_id;
            render_track_table_row(TableScope::Playlist, tr, n + 1, Some(slot), is_cur, is_cur && is_live, liked_set.contains(tr.id.as_str()), app, p, cx)
        })
        .collect();

    let backdrop = div()
        .id("pl-popover-backdrop")
        .absolute().inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.playlist_view.close_menus();
            this.playlist_table.close_popovers();
            cx.notify();
        }));

    div()
        .id("playlist-detail-page")
        .relative().w_full().pb(p.px(40.0)).flex().flex_col()
        .child(render_playlist_hero(app, &pl, &all_songs, p, cx))
        .when(app.playlist_view.add_drawer_open, |el| el.child(render_add_tracks_panel(app, &pl, p, cx)))
        .when(!all_songs.is_empty(), |el| el.child(div().mt(p.px(8.0)).child(render_table_header(TableScope::Playlist, app, p, cx))))
        .when(row_els.is_empty(), |el| el.child(render_empty_state(!all_songs.is_empty(), p, app, cx)))
        .when(!row_els.is_empty(), |el| el.child(div().w_full().flex().flex_col().children(row_els)))
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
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
                        this.playlist_table.reset_page_transient();
                    } else {
                        this.playlist_view.add_drawer_open = true;
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
