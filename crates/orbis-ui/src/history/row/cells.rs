use super::COL_COVER_SLOT_W;
use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::Div;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_types::Track;

pub(super) fn track_cell(tr: &Track, is_active_entry: bool, track_min: f32, p: Palette) -> Div {
    let mut track_cell = div()
        .flex_1()
        .min_w(p.px(track_min))
        .pr(p.px(10.0))
        .overflow_hidden()
        .flex()
        .items_center()
        .child(
            div()
                .w(p.px(COL_COVER_SLOT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .child(
                    div()
                        .size(p.px(50.0))
                        .rounded(p.r(6.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .child(render_cover_fill(
                            tr.cover_path.as_deref(),
                            &tr.id,
                            22.0 * p.m.zoom,
                            f32::from(p.r(6.0)),
                        )),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .max_h(p.px(42.0))
                .overflow_hidden()
                .text_size(p.text(13.8))
                .line_height(p.text(19.0))
                .font_weight(if is_active_entry {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if is_active_entry { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );
    track_cell.style().flex_grow = Some(2.2);
    track_cell
}

pub(super) fn artist_cell(
    entry_id: u64,
    tr: &Track,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let artist_filter = tr.artist.clone();

    let mut artist_cell = div()
        .flex_1()
        .min_w(p.px(110.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("hist-art-{entry_id}")))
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
                    this.history_view.filter = artist_filter.clone();
                    this.history_view.filter_active = false;
                    cx.notify();
                })),
        );
    artist_cell.style().flex_grow = Some(1.1);
    artist_cell
}

pub(super) fn album_cell(entry_id: u64, tr: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> Div {
    let album_key = tr.cluster_key();

    let mut album_cell = div()
        .flex_1()
        .min_w(p.px(120.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("hist-alb-{entry_id}")))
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
    album_cell.style().flex_grow = Some(1.3);
    album_cell
}
