mod cells;
use super::popover::render_columns_popover;
use super::state::{TrackFilterColumn, TrackSortColumn, TracksPopover};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use cells::{filterable_header, simple_sort_header};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub const COL_IDX_W: f32 = 50.0;
pub const COL_TRACK_GROW: f32 = 2.2;
pub const COL_HEART_W: f32 = 42.0;
pub const COL_LEN_W: f32 = 88.0;
pub const COL_ARTIST_GROW: f32 = 1.1;
pub const COL_ALBUM_GROW: f32 = 1.25;
pub const COL_FMT_W: f32 = 136.0;
pub const COL_GENRE_W: f32 = 124.0;
pub const COL_OPT_W: f32 = 74.0;

pub fn render_table_header(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.tracks_view;
    let cols = app.layout.tracks_visible_cols(st.columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let gear_open = st.popover == Some(TracksPopover::Columns);

    let track_hdr = filterable_header(
        app,
        "hdr-track",
        t(loc, "tracks.col_track"),
        TrackSortColumn::Title,
        TrackFilterColumn::Title,
        track_min,
        COL_TRACK_GROW,
        p,
        cx,
    );
    let artist_hdr = filterable_header(
        app,
        "hdr-artist",
        t(loc, "tracks.col_artist"),
        TrackSortColumn::Artist,
        TrackFilterColumn::Artist,
        artist_min,
        COL_ARTIST_GROW,
        p,
        cx,
    );
    let album_hdr = filterable_header(
        app,
        "hdr-album",
        t(loc, "tracks.col_album"),
        TrackSortColumn::Album,
        TrackFilterColumn::Album,
        album_min,
        COL_ALBUM_GROW,
        p,
        cx,
    );

    div()
        .w_full()
        .h(p.px(40.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .when(cols.index, |el| {
            el.child(
                simple_sort_header("hdr-idx", "#", TrackSortColumn::Index, st, p, cx)
                    .w(p.px(COL_IDX_W))
                    .flex_shrink_0()
                    .justify_center(),
            )
        })
        .child(track_hdr)
        .child(div().w(p.px(COL_HEART_W)).flex_shrink_0())
        .when(cols.length, |el| {
            el.child(
                simple_sort_header(
                    "hdr-len",
                    t(loc, "tracks.col_length"),
                    TrackSortColumn::Duration,
                    st,
                    p,
                    cx,
                )
                .w(p.px(COL_LEN_W))
                .flex_shrink_0(),
            )
        })
        .when(cols.artist, |el| el.child(artist_hdr))
        .when(cols.album, |el| el.child(album_hdr))
        .when(cols.format, |el| {
            el.child(
                simple_sort_header(
                    "hdr-fmt",
                    t(loc, "tracks.col_format"),
                    TrackSortColumn::Format,
                    st,
                    p,
                    cx,
                )
                .w(p.px(COL_FMT_W))
                .flex_shrink_0(),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                simple_sort_header(
                    "hdr-genre",
                    t(loc, "tracks.col_genre"),
                    TrackSortColumn::Genre,
                    st,
                    p,
                    cx,
                )
                .w(p.px(COL_GENRE_W))
                .flex_shrink_0(),
            )
        })
        .child(
            div()
                .relative()
                .w(p.px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("tracks-cols-btn")
                        .size(p.px(28.0))
                        .rounded(p.r(999.0))
                        .bg(if gear_open {
                            p.active_glass
                        } else {
                            rgba(0x00000000)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg(
                            "settings",
                            15.0 * p.m.zoom,
                            if gear_open { p.accent } else { p.subtle },
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.active_search = None;
                            this.tracks_view.toggle_popover(TracksPopover::Columns);
                            cx.notify();
                        })),
                )
                .when(gear_open, |el| el.child(render_columns_popover(app, p, cx))),
        )
        .into_any_element()
}
