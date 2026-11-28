mod header;
mod ops;
mod picker;
mod rows;
pub mod state;
mod toolbar;

pub use state::PlaylistViewState;

use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled,
    deferred, div, prelude::*,
};
use header::render_playlist_hero;
use picker::render_add_tracks_panel;
use rows::{render_playlist_row, render_playlist_table_header};
use state::resolve_playlist_rows;
use std::collections::HashSet;
use toolbar::{render_empty_state, render_playlist_toolbar};

pub fn render_playlist_page(
    app: &OrbisApp,
    key: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key).cloned() else {
        return div().into_any_element();
    };
    let all_songs: Vec<_> = pl
        .songs
        .iter()
        .filter_map(|id| app.track_by_id(id))
        .collect();
    let visible = resolve_playlist_rows(
        &pl.songs,
        app.playlist_view.sort,
        &app.playlist_view.filter,
        |id| app.track_by_id(id),
    );
    let cur_id = app.current_track().map(|tr| tr.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let liked_set: HashSet<&str> = app.session.liked.iter().map(String::as_str).collect();
    let has_menu = app.playlist_view.has_open_menu();

    let mut row_els = Vec::with_capacity(visible.len());
    for (display_idx, (song_idx, tr)) in visible.iter().enumerate() {
        let is_cur = tr.id == cur_id;
        let liked = liked_set.contains(tr.id.as_str());
        row_els.push(render_playlist_row(
            &pl,
            *song_idx,
            display_idx + 1,
            tr,
            is_cur,
            is_cur && is_live,
            liked,
            app,
            p,
            cx,
        ));
    }

    let backdrop = div()
        .id("pl-popover-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.playlist_view.close_menus();
                cx.notify();
            }),
        );

    div()
        .id("playlist-detail-page")
        .relative()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(render_playlist_hero(app, &pl, &all_songs, p, cx))
        .when(app.playlist_view.add_drawer_open, |el| {
            el.child(render_add_tracks_panel(app, &pl, p, cx))
        })
        .when(!all_songs.is_empty(), |el| {
            el.child(render_playlist_toolbar(app, p, cx))
        })
        .when(!all_songs.is_empty(), |el| {
            el.child(render_playlist_table_header(app, p))
        })
        .when(row_els.is_empty(), |el| {
            el.child(render_empty_state(!all_songs.is_empty(), p, app, cx))
        })
        .when(!row_els.is_empty(), |el| {
            el.child(div().w_full().flex().flex_col().children(row_els))
        })
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}
