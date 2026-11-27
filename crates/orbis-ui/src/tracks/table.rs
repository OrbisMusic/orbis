use super::state::{TrackFilterColumn, TrackSortColumn, TracksPopover, format_spec_label};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use orbis_types::{Track, format_clock};

const COL_IDX_W: f32 = 52.0;
const COL_HEART_W: f32 = 42.0;
const COL_LEN_W: f32 = 76.0;
const COL_FMT_W: f32 = 124.0;
const COL_GENRE_W: f32 = 118.0;
const COL_OPT_W: f32 = 42.0;

pub fn render_table_header(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.tracks_view;
    let cols = st.columns;
    let gear_open = st.popover == Some(TracksPopover::Columns);

    let mut track_hdr = filterable_header(
        app,
        "hdr-track",
        t(loc, "tracks.col_track"),
        TrackSortColumn::Title,
        TrackFilterColumn::Title,
        p,
        cx,
    );
    track_hdr.style().flex_grow = Some(2.1);

    let mut artist_hdr = filterable_header(
        app,
        "hdr-artist",
        t(loc, "tracks.col_artist"),
        TrackSortColumn::Artist,
        TrackFilterColumn::Artist,
        p,
        cx,
    );
    artist_hdr.style().flex_grow = Some(1.1);

    let mut album_hdr = filterable_header(
        app,
        "hdr-album",
        t(loc, "tracks.col_album"),
        TrackSortColumn::Album,
        TrackFilterColumn::Album,
        p,
        cx,
    );
    album_hdr.style().flex_grow = Some(1.3);

    div()
        .w_full()
        .h(px(40.0))
        .border_b_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .when(cols.index, |el| {
            el.child(
                simple_sort_header("hdr-idx", "#", TrackSortColumn::Index, st, p, cx)
                    .w(px(COL_IDX_W))
                    .flex_shrink_0()
                    .justify_center(),
            )
        })
        .child(track_hdr)
        .child(div().w(px(COL_HEART_W)).flex_shrink_0())
        .when(cols.length, |el| {
            el.child(
                simple_sort_header("hdr-len", t(loc, "tracks.col_length"), TrackSortColumn::Duration, st, p, cx)
                    .w(px(COL_LEN_W))
                    .flex_shrink_0(),
            )
        })
        .when(cols.artist, |el| el.child(artist_hdr))
        .when(cols.album, |el| el.child(album_hdr))
        .when(cols.format, |el| {
            el.child(
                simple_sort_header("hdr-fmt", t(loc, "tracks.col_format"), TrackSortColumn::Format, st, p, cx)
                    .w(px(COL_FMT_W))
                    .flex_shrink_0(),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                simple_sort_header("hdr-genre", t(loc, "tracks.col_genre"), TrackSortColumn::Genre, st, p, cx)
                    .w(px(COL_GENRE_W))
                    .flex_shrink_0(),
            )
        })
        .child(
            div()
                .w(px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("tracks-cols-btn")
                        .size(px(28.0))
                        .rounded(px(999.0))
                        .bg(if gear_open { p.active_glass } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("settings", 15.0, if gear_open { p.accent } else { p.subtle }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.toggle_popover(TracksPopover::Columns);
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

pub fn render_track_table_row(
    tr: &Track,
    row_num: usize,
    is_current: bool,
    is_playing: bool,
    liked: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let cols = app.tracks_view.columns;
    let tid_play = tr.id.clone();
    let tid_like = tr.id.clone();
    let tid_alb = tr.id.clone();
    let tid_opt = tr.id.clone();
    let artist_filter = tr.artist.clone();
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let row_bg = if is_current {
        Rgba { a: 0.13, ..p.accent }
    } else {
        rgba(0x00000000)
    };
    let hover_bg = Rgba { a: 0.08, ..p.accent };

    let mut track_cell = div()
        .flex_1()
        .min_w(px(180.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(14.0))
        .overflow_hidden()
        .child(
            div()
                .size(px(44.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .bg(p.card)
                .flex_shrink_0()
                .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 20.0, 6.0)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .max_h(px(38.0))
                .overflow_hidden()
                .text_size(px(13.6))
                .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_current { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );
    track_cell.style().flex_grow = Some(2.1);

    let mut artist_cell = div()
        .flex_1()
        .min_w(px(110.0))
        .px(px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-art-{}", tr.id)))
                .max_h(px(36.0))
                .overflow_hidden()
                .text_size(px(13.0))
                .text_color(p.accent)
                .cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.artist_query = artist_filter.clone();
                    this.tracks_view.active_search = None;
                    cx.notify();
                })),
        );
    artist_cell.style().flex_grow = Some(1.1);

    let mut album_cell = div()
        .flex_1()
        .min_w(px(120.0))
        .px(px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-alb-{}", tr.id)))
                .max_h(px(36.0))
                .overflow_hidden()
                .text_size(px(13.0))
                .text_color(p.accent)
                .cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.album.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.close_popovers();
                    this.modal = Some(ModalKind::AlbumDetail(tid_alb.clone()));
                    cx.notify();
                })),
        );
    album_cell.style().flex_grow = Some(1.3);

    div()
        .id(SharedString::from(format!("tracks-row-{}", tr.id)))
        .relative()
        .w_full()
        .min_h(px(62.0))
        .py(px(8.0))
        .bg(row_bg)
        .border_b_1()
        .border_color(p.row_border)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .when(is_current, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(4.0))
                    .w(px(9.0))
                    .h(px(3.0))
                    .rounded(px(2.0))
                    .bg(p.accent),
            )
        })
        .when(cols.index, |el| {
            el.child(
                div()
                    .w(px(COL_IDX_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if is_playing {
                        icon_svg("audio-lines", 13.5, p.accent).into_any_element()
                    } else {
                        div()
                            .text_size(px(12.4))
                            .text_color(if is_current { p.accent } else { p.muted })
                            .child(row_num.to_string())
                            .into_any_element()
                    }),
            )
        })
        .child(track_cell)
        .child(
            div()
                .w(px(COL_HEART_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("tr-like-{}", tr.id)))
                        .size(px(30.0))
                        .rounded(px(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            if liked { "heart-fill" } else { "heart" },
                            15.5,
                            if liked { p.accent } else { Rgba { a: 0.72, ..p.accent } },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(&tid_like);
                            cx.notify();
                        })),
                ),
        )
        .when(cols.length, |el| {
            el.child(
                div()
                    .w(px(COL_LEN_W))
                    .px(px(10.0))
                    .flex_shrink_0()
                    .text_size(px(12.4))
                    .text_color(p.subtle)
                    .child(format_clock(tr.duration)),
            )
        })
        .when(cols.artist, |el| el.child(artist_cell))
        .when(cols.album, |el| el.child(album_cell))
        .when(cols.format, |el| {
            el.child(
                div()
                    .w(px(COL_FMT_W))
                    .px(px(10.0))
                    .flex_shrink_0()
                    .flex()
                    .items_baseline()
                    .gap(px(5.0))
                    .overflow_hidden()
                    .child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(fmt_tag))
                    .child(div().text_size(px(11.2)).text_color(p.muted).truncate().child(fmt_detail)),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                div()
                    .w(px(COL_GENRE_W))
                    .px(px(10.0))
                    .flex_shrink_0()
                    .text_size(px(12.2))
                    .text_color(p.subtle)
                    .truncate()
                    .child(resolve_track_genre(tr)),
            )
        })
        .child(
            div()
                .w(px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("tr-opt-{}", tr.id)))
                        .size(px(30.0))
                        .rounded(px(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("ellipsis", 16.0, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.close_popovers();
                            this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                            cx.notify();
                        })),
                ),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tracks_view.close_popovers();
            this.play_from_tracks_view(&tid_play);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_empty_state(has_tracks: bool, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let msg = if has_tracks {
        t(loc, "tracks.empty_filtered")
    } else {
        t(loc, "tracks.empty_library")
    };
    let btn_lbl = if has_tracks {
        t(loc, "tracks.clear_filters")
    } else {
        t(loc, "nav.import_music")
    };

    div()
        .w_full()
        .py(px(56.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .child(icon_svg("music-2", 28.0, p.muted))
        .child(div().text_size(px(14.0)).text_color(p.subtle).child(msg))
        .child(
            div()
                .id("tracks-empty-cta")
                .h(px(34.0))
                .px(px(16.0))
                .rounded(px(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_tracks {
                        this.tracks_view.clear_filters();
                    } else {
                        this.import_default_music_folder(cx);
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn simple_sort_header(
    id: &'static str,
    label: &'static str,
    col: TrackSortColumn,
    st: &super::state::TracksViewState,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let active = st.sort_col == col;
    div()
        .id(id)
        .h(px(28.0))
        .px(px(10.0))
        .border_r_1()
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(px(5.0))
        .cursor_pointer()
        .text_size(px(12.2))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.accent } else { p.muted })
        .hover(|s| s.text_color(p.ink))
        .child(label)
        .when(active, |el| {
            el.child(div().text_size(px(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" }))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tracks_view.toggle_sort(col);
            this.tracks_view.close_popovers();
            cx.notify();
        }))
}

fn filterable_header(
    app: &OrbisApp,
    id: &'static str,
    label: &'static str,
    sort_col: TrackSortColumn,
    filter_col: TrackFilterColumn,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Div {
    let st = &app.tracks_view;
    let is_sorted = st.sort_col == sort_col;
    let is_editing = st.active_search == Some(filter_col);
    let query = st.query_for(filter_col);
    let has_query = !query.trim().is_empty();

    if is_editing {
        let display = if query.is_empty() {
            t(app.session.locale, "tracks.filter_placeholder").to_string()
        } else {
            format!("{query}|")
        };
        return div()
            .flex_1()
            .min_w(px(120.0))
            .h(px(30.0))
            .mx(px(4.0))
            .px(px(8.0))
            .rounded(px(7.0))
            .bg(p.card)
            .border_1()
            .border_color(p.accent)
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(icon_svg("search", 13.0, p.accent))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(px(12.2))
                    .text_color(if query.is_empty() { p.muted } else { p.ink })
                    .truncate()
                    .child(display),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-clr")))
                    .size(px(20.0))
                    .rounded(px(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 12.0, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.tracks_view.query_mut(filter_col).clear();
                        this.tracks_view.active_search = None;
                        cx.notify();
                    })),
            );
    }

    div()
        .flex_1()
        .min_w(px(120.0))
        .h(px(28.0))
        .px(px(10.0))
        .border_r_1()
        .border_color(p.row_border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .child(
            div()
                .id(SharedString::from(format!("{id}-sort")))
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .text_size(px(12.2))
                .font_weight(if is_sorted { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_sorted { p.accent } else { p.muted })
                .hover(|s| s.text_color(p.ink))
                .child(div().truncate().child(label))
                .when(is_sorted, |el| {
                    el.child(div().text_size(px(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" }))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tracks_view.toggle_sort(sort_col);
                    this.tracks_view.close_popovers();
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-find")))
                .size(px(24.0))
                .rounded(px(999.0))
                .flex_shrink_0()
                .bg(if has_query { p.active_glass } else { rgba(0x00000000) })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("search", 13.5, if has_query { p.accent } else { p.subtle }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.close_popovers();
                    this.tracks_view.active_search = Some(filter_col);
                    cx.notify();
                })),
        )
}
