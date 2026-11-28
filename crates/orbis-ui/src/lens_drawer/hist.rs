use crate::theme::Palette;
use gpui::{Div, FontWeight, ParentElement, Styled, div};

pub(super) fn hist_section(
    title: &'static str,
    buckets: &[orbis_types::FacetBucket],
    total: f32,
    p: Palette,
) -> Div {
    let rows = buckets.iter().take(5).map(|b| {
        let frac = (b.count as f32 / total).clamp(0.05, 1.0);
        div()
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(
                div()
                    .w(p.px(130.0))
                    .text_size(p.text(11.4))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .truncate()
                    .child(b.label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .h(p.px(7.0))
                    .rounded(p.r(999.0))
                    .bg(p.canvas)
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(frac))
                            .rounded(p.r(999.0))
                            .bg(p.accent),
                    ),
            )
            .child(
                div()
                    .w(p.px(28.0))
                    .text_size(p.text(11.2))
                    .text_color(p.muted)
                    .child(b.count.to_string()),
            )
    });
    div()
        .flex_1()
        .min_w(p.px(220.0))
        .p(p.px(12.0))
        .rounded(p.r(10.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(6.0))
        .child(
            div()
                .text_size(p.text(10.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(title),
        )
        .children(rows)
}
