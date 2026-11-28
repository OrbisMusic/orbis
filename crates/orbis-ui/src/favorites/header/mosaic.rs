use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::theme::Palette;
use gpui::Div;
use gpui::{ParentElement, Styled, div};
use orbis_types::Track;

/// Collage artwork: 2x2 album mosaic, single cover, or a heart placeholder.
pub(super) fn render_collage_mosaic(tiles: &[&Track], p: Palette) -> Div {
    let z = p.m.zoom;
    if tiles.len() >= 4 {
        let cell = |tr: &Track| {
            div()
                .size(p.px(39.0))
                .rounded(p.r(6.0))
                .overflow_hidden()
                .bg(p.canvas)
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    16.0 * z,
                    f32::from(p.r(6.0)),
                ))
        };
        div()
            .size(p.px(82.0))
            .rounded(p.r(11.0))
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
    } else if let Some(first) = tiles.first() {
        div()
            .size(p.px(82.0))
            .rounded(p.r(11.0))
            .overflow_hidden()
            .bg(p.canvas)
            .flex_shrink_0()
            .child(render_cover_fill(
                first.cover_path.as_deref(),
                &first.id,
                34.0 * z,
                f32::from(p.r(11.0)),
            ))
    } else {
        div()
            .size(p.px(82.0))
            .rounded(p.r(11.0))
            .bg(p.active_glass)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("heart-fill", 30.0 * z, p.accent))
    }
}
