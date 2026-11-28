use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::Track;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_row_main(
    tr: &Track,
    slot: usize,
    is_current: bool,
    is_live: bool,
    fmt_badge: Option<String>,
    status_line: Option<String>,
    mono: &SharedString,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Stateful<Div> {
    let z = p.m.zoom;
    div()
        .id(SharedString::from(format!("q-main-{slot}")))
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .items_center()
        .gap(p.px(13.0))
        .cursor_pointer()
        .child(
            div()
                .size(p.px(if is_current { 48.0 } else { 42.0 }))
                .rounded(p.r(7.0))
                .overflow_hidden()
                .bg(p.card)
                .flex_shrink_0()
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    22.0 * z,
                    f32::from(p.r(7.0)),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .min_w(px(0.0))
                                .text_size(p.text(14.0))
                                .font_weight(if is_current {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_live { p.accent } else { p.ink })
                                .truncate()
                                .child(tr.title.clone()),
                        )
                        .when_some(fmt_badge, |el, badge| {
                            el.child(
                                div()
                                    .px(p.px(6.0))
                                    .py(p.px(1.5))
                                    .rounded(p.r(5.0))
                                    .flex_shrink_0()
                                    .bg(p.badge_bg)
                                    .border(p.bw())
                                    .border_color(p.badge_border)
                                    .font_family(mono.clone())
                                    .text_size(p.text(9.6))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child(badge),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(p.text(12.2))
                        .text_color(p.subtle)
                        .truncate()
                        .child(format!("{} · {}", tr.artist, tr.album)),
                )
                .when_some(status_line, |el, line| {
                    el.child(
                        div()
                            .mt(p.px(2.0))
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .child(
                                div()
                                    .size(p.px(16.0))
                                    .rounded(p.r(999.0))
                                    .bg(p.accent)
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(p.text(9.2))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.primary_ink)
                                    .child("H"),
                            )
                            .child(
                                div()
                                    .text_size(p.text(11.4))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(line),
                            ),
                    )
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.jump_to_queue_slot(slot);
            cx.notify();
        }))
}
