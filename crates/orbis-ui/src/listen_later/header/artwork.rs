use crate::cover::{corner_mask, render_cover_fill};
use crate::theme::Palette;
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, rgba};
use orbis_types::Track;

/// Hero artwork: 2x2 collage, single lead cover, or an empty vinyl placeholder.
pub(super) fn render_hero_artwork(covers: &[&Track], cover_sz: f32, p: Palette) -> AnyElement {
    let z = p.m.zoom;
    if covers.len() >= 4 {
        let cell = |idx: usize| {
            let tr = covers[idx];
            div()
                .flex_1()
                .h_full()
                .overflow_hidden()
                .bg(p.card)
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    26.0 * z,
                    0.0,
                ))
        };
        div()
            .relative()
            .size(p.px(cover_sz))
            .rounded(p.r(12.0))
            .overflow_hidden()
            .bg(p.card)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(div().flex_1().w_full().flex().child(cell(0)).child(cell(1)))
            .child(div().flex_1().w_full().flex().child(cell(2)).child(cell(3)))
            .child(corner_mask(f32::from(p.r(12.0)), p.card))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(p.r(12.0))
                    .border(p.bw())
                    .border_color(rgba(0xffffff1c)),
            )
            .into_any_element()
    } else if let Some(&lead) = covers.first() {
        div()
            .relative()
            .size(p.px(cover_sz))
            .rounded(p.r(12.0))
            .overflow_hidden()
            .bg(p.card)
            .flex_shrink_0()
            .child(render_cover_fill(
                lead.cover_path.as_deref(),
                &lead.id,
                54.0 * z,
                f32::from(p.r(12.0)),
            ))
            .child(corner_mask(f32::from(p.r(12.0)), p.card))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(p.r(12.0))
                    .border(p.bw())
                    .border_color(rgba(0xffffff1c)),
            )
            .into_any_element()
    } else {
        let disc_sz = cover_sz * 0.56;
        let hole_sz = cover_sz * 0.16;
        div()
            .size(p.px(cover_sz))
            .rounded(p.r(12.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(p.px(disc_sz))
                    .rounded(p.r(999.0))
                    .bg(p.active_glass)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(p.px(hole_sz))
                            .rounded(p.r(999.0))
                            .bg(p.canvas)
                            .border(p.bw())
                            .border_color(p.edge),
                    ),
            )
            .into_any_element()
    }
}
