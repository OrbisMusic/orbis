use crate::skeleton::{skeleton_bar_px, skeleton_box};
use crate::theme::Palette;
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, prelude::*};

pub(super) fn render_player_skeleton(player_h: f32, compact: bool, left_max: f32, text_max: f32, cover: f32, p: Palette) -> AnyElement {
    let dot = |sz: f32| skeleton_box(p).size(p.px(sz)).rounded(p.r(999.0));
    let left = div()
        .min_w(p.px(0.0))
        .max_w(p.px(left_max))
        .flex()
        .items_center()
        .gap(p.px(if compact { 9.0 } else { 12.0 }))
        .child(skeleton_box(p).size(p.px(cover)).rounded(p.r(8.0)).flex_shrink_0())
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_w(p.px(text_max))
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(skeleton_bar_px(if compact { 86.0 } else { 124.0 }, 11.0, p))
                .child(skeleton_bar_px(if compact { 58.0 } else { 82.0 }, 9.0, p)),
        )
        .child(dot(22.0).flex_shrink_0());

    let transport = div()
        .flex()
        .items_center()
        .gap(p.px(if compact { 8.0 } else { 12.0 }))
        .child(dot(18.0))
        .child(dot(22.0))
        .child(dot(if compact { 32.0 } else { 36.0 }))
        .child(dot(22.0))
        .child(dot(18.0));

    let center = div()
        .flex_1()
        .min_w(p.px(0.0))
        .max_w(p.px(780.0))
        .flex()
        .when(compact, |el| el.flex_col().items_center().justify_center().gap(p.px(6.0)))
        .when(!compact, |el| el.items_center().gap(p.px(20.0)))
        .child(transport)
        .child(
            div()
                .flex_1()
                .min_w(p.px(60.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(skeleton_box(p).flex_1().h(p.px(if compact { 12.0 } else { 18.0 })).rounded(p.r(6.0)))
                .child(skeleton_bar_px(42.0, 9.0, p)),
        );

    let right = div()
        .flex()
        .items_center()
        .gap(p.px(if compact { 8.0 } else { 12.0 }))
        .child(dot(22.0))
        .child(dot(22.0))
        .when(!compact, |el| el.child(dot(22.0)).child(skeleton_bar_px(72.0, 6.0, p)));

    div()
        .h(p.px(player_h))
        .w_full()
        .px(p.px(if compact { 16.0 } else { 28.0 }))
        .bg(p.player)
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(if compact { 14.0 } else { 24.0 }))
                .opacity(0.65)
                .child(left)
                .child(center)
                .child(right),
        )
        .into_any_element()
}
