use super::super::table_header::{COL_ALBUM_GROW, COL_ARTIST_GROW, COL_TRACK_GROW};
use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_types::Track;

pub(super) fn track_cell(tr: &Track, is_current: bool, track_min: f32, p: Palette) -> Div {
    let z = p.m.zoom;
    let mut track_cell = div()
        .flex_1()
        .min_w(p.px(track_min))
        .px(p.px(10.0))
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .overflow_hidden()
        .child(
            div()
                .size(p.px(44.0))
                .rounded(p.r(6.0))
                .overflow_hidden()
                .bg(p.card)
                .flex_shrink_0()
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    20.0 * z,
                    f32::from(p.r(6.0)),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .max_h(p.px(42.0))
                .overflow_hidden()
                .text_size(p.text(13.6))
                .line_height(p.text(19.0))
                .font_weight(if is_current {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if is_current { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );
    track_cell.style().flex_grow = Some(COL_TRACK_GROW);
    track_cell
}

pub(super) fn artist_cell(
    tr: &Track,
    artist_min: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let artist_filter = tr.artist.clone();
    let mut artist_cell = div()
        .flex_1()
        .min_w(p.px(artist_min))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-art-{}", tr.id)))
                .max_h(p.px(40.0))
                .overflow_hidden()
                .text_size(p.text(13.0))
                .line_height(p.text(18.0))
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
    artist_cell.style().flex_grow = Some(COL_ARTIST_GROW);
    artist_cell
}

pub(super) fn album_cell(
    tr: &Track,
    album_min: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let album_key = tr.cluster_key();
    let mut album_cell = div()
        .flex_1()
        .min_w(p.px(album_min))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("tr-alb-{}", tr.id)))
                .max_h(p.px(40.0))
                .overflow_hidden()
                .text_size(p.text(13.0))
                .line_height(p.text(18.0))
                .text_color(p.accent)
                .cursor_pointer()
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
    album_cell
}
