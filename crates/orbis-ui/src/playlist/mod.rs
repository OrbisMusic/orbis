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
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use header::render_playlist_hero;
use picker::render_add_tracks_panel;

pub fn render_playlist_page(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key) else {
        return div().into_any_element();
    };
    let all_songs: Vec<_> = pl.songs.iter().filter_map(|id| app.track_by_id(id)).collect();
    let visible =
        app.playlist_table.playlist_slots(&pl.songs, app.tracks_rev, &app.session.ratings, &app.session.play_counts, app.stats_rev, |id| app.track_by_id(id));
    let has_menu = app.playlist_view.has_open_menu() || app.playlist_table.popover.is_some();

    // Same table as the Tracks page (sort, column search, columns, hover bar); `#` is the playlist's own order.
    let row_at = |n: usize| visible.get(n).and_then(|&slot| Some((app.track_by_id(pl.songs.get(slot)?)?, Some(slot))));
    let rows = (!visible.is_empty()).then(|| render_page_table_rows(TableScope::Playlist, visible.len(), row_at, app, p, cx));

    let backdrop = div().id("pl-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.playlist_view.close_menus();
            this.playlist_table.close_popovers();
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
        .child(render_playlist_hero(app, pl, &all_songs, p, cx))
        .when(app.playlist_view.add_drawer_open, |el| el.child(render_add_tracks_panel(app, pl, p, cx)))
        .when(!all_songs.is_empty(), |el| {
            el.child(div().mt(p.px(8.0)).child(render_tracks_toolbar(TableScope::Playlist, app, p, cx)).child(render_table_header(
                TableScope::Playlist,
                app,
                p,
                cx,
            )))
        })
        .when(rows.is_none(), |el| el.child(render_empty_state(!all_songs.is_empty(), pl.smart.as_ref().map(|_| pl.key.clone()), p, app, cx)))
        .when_some(rows, |el, rows| el.child(rows))
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn render_empty_state(has_songs: bool, smart_key: Option<String>, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let title = t(loc, if has_songs { "playlist.empty_filtered" } else { "playlist.empty_title" });
    let btn_lbl = t(
        loc,
        if has_songs {
            "tracks.clear_filters"
        } else if smart_key.is_some() {
            "smart.edit_rules"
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
        .child(icon_svg("list-music", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title))
        .when(!has_songs && smart_key.is_none(), |el| el.child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "playlist.empty_desc"))))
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
                .when(!has_songs && smart_key.is_none(), |el| el.child(icon_svg("plus", 13.5 * p.m.zoom, p.primary_ink)))
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_songs {
                        this.playlist_table.reset_page_transient();
                    } else if let Some(key) = &smart_key {
                        this.open_smart_editor(Some(key.clone()));
                    } else {
                        this.playlist_view.add_drawer_open = true;
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
