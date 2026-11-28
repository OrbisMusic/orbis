use crate::cover::{corner_mask, render_cover_fill};
use crate::theme::Palette;
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, rgba};
use orbis_types::{Playlist, Track};
use std::collections::HashSet;

pub(super) fn render_playlist_mosaic(
    pl: &Playlist,
    songs: &[&Track],
    size_px: f32,
    p: Palette,
) -> AnyElement {
    let mut seen = HashSet::new();
    let tiles: Vec<&Track> = songs
        .iter()
        .copied()
        .filter(|t| seen.insert(t.cluster_key()))
        .take(4)
        .collect();
    if tiles.len() >= 4 {
        let cell_sz = (size_px - 4.0) * 0.5;
        let cell = |tr: &Track| {
            div()
                .size(p.px(cell_sz))
                .rounded(p.r(6.0))
                .overflow_hidden()
                .bg(p.canvas)
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    cell_sz * 0.36 * p.m.zoom,
                    f32::from(p.r(6.0)),
                ))
        };
        return div()
            .size(p.px(size_px))
            .rounded(p.r(10.0))
            .overflow_hidden()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(p.px(4.0))
            .child(
                div()
                    .flex()
                    .gap(p.px(4.0))
                    .child(cell(tiles[0]))
                    .child(cell(tiles[1])),
            )
            .child(
                div()
                    .flex()
                    .gap(p.px(4.0))
                    .child(cell(tiles[2]))
                    .child(cell(tiles[3])),
            )
            .into_any_element();
    }
    let (cover, seed) = if let Some(lead) = tiles.first() {
        (lead.cover_path.as_deref(), lead.id.as_str())
    } else {
        (None, pl.key.as_str())
    };
    div()
        .relative()
        .size(p.px(size_px))
        .rounded(p.r(10.0))
        .overflow_hidden()
        .bg(p.canvas)
        .flex_shrink_0()
        .child(render_cover_fill(
            cover,
            seed,
            size_px * 0.36 * p.m.zoom,
            f32::from(p.r(10.0)),
        ))
        .child(corner_mask(f32::from(p.r(10.0)), p.card))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(p.r(10.0))
                .border(p.bw())
                .border_color(rgba(0xffffff18)),
        )
        .into_any_element()
}
