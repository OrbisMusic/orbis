use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_types::Track;

pub(super) fn render_track_cell(tr: &Track, is_current: bool, p: Palette) -> Div {
    let z = p.m.zoom;
    let mut cell = div()
        .flex_1()
        .min_w(p.px(160.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(p.px(12.0))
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
    cell.style().flex_grow = Some(2.2);
    cell
}

pub(super) fn render_artist_cell(
    tr: &Track,
    song_idx: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let artist_q = tr.artist.clone();
    let mut cell = div()
        .flex_1()
        .min_w(p.px(100.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("pl-art-{song_idx}-{}", tr.id)))
                .max_h(p.px(40.0))
                .overflow_hidden()
                .text_size(p.text(12.8))
                .line_height(p.text(18.0))
                .text_color(p.accent)
                .cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .child(tr.artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.playlist_view.filter = artist_q.clone();
                    this.playlist_view.filter_active = false;
                    cx.notify();
                })),
        );
    cell.style().flex_grow = Some(1.1);
    cell
}

pub(super) fn render_album_cell(
    tr: &Track,
    song_idx: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let album_key = tr.cluster_key();
    let mut cell = div()
        .flex_1()
        .min_w(p.px(110.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("pl-alb-{song_idx}-{}", tr.id)))
                .max_h(p.px(40.0))
                .overflow_hidden()
                .text_size(p.text(12.8))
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
    cell.style().flex_grow = Some(1.25);
    cell
}
