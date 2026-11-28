mod actions;
mod cells;
mod empty;
use super::state::format_spec_label;
use super::table_header::{COL_FMT_W, COL_GENRE_W, COL_IDX_W, COL_LEN_W};
use crate::assets::icon_svg;
use crate::genre_catalog::resolve_track_genre;
use crate::state::OrbisApp;
use crate::theme::Palette;
use actions::{like_cell, options_cell};
use cells::{album_cell, artist_cell, track_cell};
pub use empty::render_empty_state;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use orbis_types::{ListenLaterKind, Track, format_clock};

#[allow(clippy::too_many_arguments)]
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
    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let cols = app.layout.tracks_visible_cols(app.tracks_view.columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let tid_play = tr.id.clone();
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let row_bg = if is_current {
        Rgba {
            a: 0.13,
            ..p.accent
        }
    } else {
        rgba(0x00000000)
    };
    let hover_bg = Rgba {
        a: 0.08,
        ..p.accent
    };

    let track_cell = track_cell(tr, is_current, track_min, p);
    let artist_cell = artist_cell(tr, artist_min, p, cx);
    let album_cell = album_cell(tr, album_min, p, cx);

    div()
        .id(SharedString::from(format!("tracks-row-{}", tr.id)))
        .relative()
        .w_full()
        .h(p.px(62.0))
        .py(p.px(8.0))
        .bg(row_bg)
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .when(is_current && !cols.index, |el| {
            el.child(
                div()
                    .absolute()
                    .left_0()
                    .w(p.px(3.0))
                    .h(p.px(28.0))
                    .rounded_r(p.r(3.0))
                    .bg(p.accent),
            )
        })
        .when(cols.index, |el| {
            el.child(
                div()
                    .relative()
                    .w(p.px(COL_IDX_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(is_current, |cell| {
                        cell.child(
                            div()
                                .absolute()
                                .left(p.px(4.0))
                                .w(p.px(8.0))
                                .h(p.px(3.0))
                                .rounded(p.r(2.0))
                                .bg(p.accent),
                        )
                    })
                    .child(if is_playing {
                        icon_svg("audio-lines", 13.5 * z, p.accent).into_any_element()
                    } else {
                        div()
                            .text_size(p.text(12.4))
                            .text_color(if is_current { p.accent } else { p.muted })
                            .child(row_num.to_string())
                            .into_any_element()
                    }),
            )
        })
        .child(track_cell)
        .child(like_cell(tr, liked, p, cx))
        .when(cols.length, |el| {
            el.child(
                div()
                    .w(p.px(COL_LEN_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .font_family(mono.clone())
                    .text_size(p.text(12.4))
                    .text_color(p.subtle)
                    .truncate()
                    .child(format_clock(tr.duration)),
            )
        })
        .when(cols.artist, |el| el.child(artist_cell))
        .when(cols.album, |el| el.child(album_cell))
        .when(cols.format, |el| {
            el.child(
                div()
                    .w(p.px(COL_FMT_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .flex()
                    .items_baseline()
                    .gap(p.px(5.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(mono.clone())
                            .text_size(p.text(11.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.subtle)
                            .child(fmt_tag),
                    )
                    .child(
                        div()
                            .min_w(px(0.0))
                            .font_family(mono.clone())
                            .text_size(p.text(11.2))
                            .text_color(p.muted)
                            .truncate()
                            .child(fmt_detail),
                    ),
            )
        })
        .when(cols.genre, |el| {
            el.child(
                div()
                    .w(p.px(COL_GENRE_W))
                    .px(p.px(10.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .text_size(p.text(12.2))
                    .text_color(p.subtle)
                    .truncate()
                    .child(resolve_track_genre(tr)),
            )
        })
        .child(options_cell(tr, in_later, p, cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tracks_view.close_popovers();
            this.tracks_view.active_search = None;
            this.play_from_tracks_view(&tid_play);
            cx.notify();
        }))
        .into_any_element()
}
