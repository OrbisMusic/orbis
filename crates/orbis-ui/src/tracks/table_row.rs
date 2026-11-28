use super::hover_actions::{bind_row_hover, render_row_hover_actions};
use super::state::format_spec_label;
use super::table_header::{
    COL_ALBUM_GROW, COL_ARTIST_GROW, COL_FMT_W, COL_GENRE_W,
    COL_HEART_W, COL_IDX_W, COL_LEN_W, COL_OPT_W, COL_RATING_W, COL_TRACK_GROW,
};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::rating::{render_rating, track_key};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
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
    let cols = app.layout.tracks_visible_cols(app.tracks_view.columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let (tid_play, tid_detail, tid_like, tid_later, tid_opt) = (
        tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(),
    );
    let row_key = format!("tracks-row-{}", tr.id);
    let is_hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let (artist_filter, album_key) = (tr.artist.clone(), tr.cluster_key());
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let row_bg = if is_current { Rgba { a: 0.13, ..p.accent } } else { rgba(0x00000000) };
    let hover_bg = Rgba { a: 0.08, ..p.accent };

    let mut track_cell = div()
        .flex_1().min_w(p.px(track_min)).px(p.px(10.0))
        .flex().items_center().gap(p.px(14.0)).overflow_hidden()
        .child(
            div()
                .size(p.px(44.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 20.0, p.r(6.0))),
        )
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).max_h(p.px(42.0)).overflow_hidden()
                .text_size(p.text(13.6)).line_height(p.px(19.0))
                .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_current { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );
    track_cell.style().flex_grow = Some(COL_TRACK_GROW);

    let mut artist_cell = div()
        .flex_1().min_w(p.px(artist_min)).px(p.px(10.0)).overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-art-{}", tr.id)))
                .max_h(p.px(40.0)).overflow_hidden()
                .text_size(p.text(13.0)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.artist_query = artist_filter.clone();
                    this.tracks_view.active_search = None;
                    cx.notify();
                })),
        );
    artist_cell.style().flex_grow = Some(COL_ARTIST_GROW);

    let mut album_cell = div()
        .flex_1().min_w(p.px(album_min)).px(p.px(10.0)).overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-alb-{}", tr.id)))
                .max_h(p.px(40.0)).overflow_hidden()
                .text_size(p.text(13.0)).line_height(p.px(18.0)).text_color(p.accent).cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.album.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_albums();
                    this.selected_album = Some(album_key.clone());
                    cx.notify();
                })),
        );
    album_cell.style().flex_grow = Some(COL_ALBUM_GROW);

    div()
        .id(SharedString::from(row_key.clone()))
        .relative().w_full().h(p.px(62.0)).py(p.px(8.0))
        .bg(row_bg).border_b(p.bw()).border_color(p.row_border)
        .flex().items_center().cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .when(is_current && !cols.index, |el| {
            el.child(div().absolute().left_0().w(p.px(3.0)).h(p.px(28.0)).rounded_r(p.r(3.0)).bg(p.accent))
        })
        .when(cols.index, |el| {
            el.child(
                div()
                    .relative().w(p.px(COL_IDX_W)).flex_shrink_0().flex().items_center().justify_center()
                    .when(is_current, |cell| {
                        cell.child(div().absolute().left(p.px(4.0)).w(p.px(8.0)).h(p.px(3.0)).rounded(p.r(2.0)).bg(p.accent))
                    })
                    .child(if is_playing {
                        icon_svg("audio-lines", 13.5 * p.m.zoom, p.accent).into_any_element()
                    } else {
                        div().text_size(p.text(12.4)).text_color(if is_current { p.accent } else { p.muted }).child(row_num.to_string()).into_any_element()
                    }),
            )
        })
        .child(track_cell)
        .child(
            div()
                .w(p.px(COL_HEART_W)).flex_shrink_0().flex().items_center().justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("tr-like-{}", tr.id)))
                        .size(p.px(30.0)).rounded(p.r(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5 * p.m.zoom, if liked { p.accent } else { Rgba { a: 0.48, ..p.accent } }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(&tid_like);
                            cx.notify();
                        })),
                ),
        )
        .when(cols.length, |el| {
            el.child(div().w(p.px(COL_LEN_W)).px(p.px(10.0)).flex_shrink_0().overflow_hidden().text_size(p.text(12.4)).text_color(p.subtle).truncate().child(format_clock(tr.duration)))
        })
        .when(cols.artist, |el| el.child(artist_cell))
        .when(cols.album, |el| el.child(album_cell))
        .when(cols.format, |el| {
            el.child(
                div()
                    .w(p.px(COL_FMT_W)).px(p.px(10.0)).flex_shrink_0()
                    .flex().items_baseline().gap(p.px(5.0)).overflow_hidden()
                    .child(div().flex_shrink_0().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(fmt_tag))
                    .child(div().min_w(p.px(0.0)).text_size(p.text(11.2)).text_color(p.muted).truncate().child(fmt_detail)),
            )
        })
        .when(cols.genre, |el| {
            el.child(div().w(p.px(COL_GENRE_W)).px(p.px(10.0)).flex_shrink_0().overflow_hidden().text_size(p.text(12.2)).text_color(p.subtle).truncate().child(resolve_track_genre(tr)))
        })
        .when(cols.rating, |el| {
            el.child(div().w(p.px(COL_RATING_W)).px(p.px(8.0)).flex_shrink_0().child(render_rating(app, track_key(&tr.id), 11.0, p, cx)))
        })
        .child(
            div()
                .w(p.px(COL_OPT_W)).flex_shrink_0().flex().items_center().justify_center().gap(p.px(4.0))
                .child(
                    div()
                        .id(SharedString::from(format!("tr-later-{}", tr.id)))
                        .size(p.px(30.0)).rounded(p.r(999.0))
                        .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_listen_later_track(&tid_later);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("tr-opt-{}", tr.id)))
                        .size(p.px(30.0)).rounded(p.r(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("ellipsis", 16.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.close_popovers();
                            this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                            cx.notify();
                        })),
                ),
        )
        .when(is_hovered, |el| {
            el.child(render_row_hover_actions(
                &row_key, &tr.id, is_playing, COL_OPT_W + 6.0,
                move |a| {
                    a.tracks_view.close_popovers();
                    a.tracks_view.active_search = None;
                    a.play_from_tracks_view(&tid_play);
                },
                app, p, cx,
            ))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_track_detail(&tid_detail, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_empty_state(has_tracks: bool, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let msg = t(loc, if has_tracks { "tracks.empty_filtered" } else { "tracks.empty_library" });
    let btn_lbl = t(loc, if has_tracks { "tracks.clear_filters" } else { "nav.import_music" });

    div()
        .w_full().py(p.px(56.0)).flex().flex_col().items_center().gap(p.px(12.0))
        .child(icon_svg("music-2", 28.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(14.0)).text_color(p.subtle).child(msg))
        .child(
            div()
                .id("tracks-empty-cta")
                .h(p.px(34.0)).px(p.px(16.0)).rounded(p.r(999.0))
                .bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().cursor_pointer()
                .text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_tracks { this.tracks_view.clear_filters(); } else { this.import_default_music_folder(cx); }
                    cx.notify();
                })),
        )
        .into_any_element()
}
