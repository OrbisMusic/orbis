use crate::markdown::render_markdown;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div, prelude::*,
};

/// Last two prior Q/A turns (excluding the current one).
pub(super) fn render_prev_turns(app: &OrbisApp, p: Palette) -> Vec<AnyElement> {
    app.engine_ui
        .ai_history
        .iter()
        .rev()
        .skip(1)
        .take(2)
        .enumerate()
        .map(|(i, (q_txt, a_txt))| {
            div()
                .id(("cmdk-hist", i))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .text_size(p.text(10.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.muted)
                        .truncate()
                        .child(format!("> {q_txt}")),
                )
                .child(
                    div()
                        .text_size(p.text(11.4))
                        .text_color(p.subtle)
                        .truncate()
                        .child(a_txt.clone()),
                )
                .into_any_element()
        })
        .collect()
}

pub(super) fn render_ai_card(app: &OrbisApp, p: Palette) -> Option<AnyElement> {
    let busy = app.engine_ui.ai_busy;
    (busy || app.engine_ui.ai_reply.is_some()).then(|| {
        let lbl = app
            .engine_ui
            .ai_stream_backend
            .clone()
            .unwrap_or_else(|| app.active_ai_label());
        let pending_actions = app.engine_ui.ai_actions_pending;
        div()
            .w_full()
            .px(p.px(14.0))
            .py(p.px(11.0))
            .rounded(p.r(12.0))
            .bg(p.active_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .flex_col()
            .gap(p.px(8.0))
            .when(busy, |box_el| {
                let status = if pending_actions {
                    format!("{lbl} · Applying actions")
                } else {
                    lbl.clone()
                };
                box_el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .child(div().size(p.px(6.0)).rounded(p.r(999.0)).bg(p.accent))
                        .child(
                            div()
                                .text_size(p.text(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(status),
                        ),
                )
            })
            .when_some(app.engine_ui.ai_reply.as_deref(), |box_el, reply| {
                box_el.child(render_markdown(reply, p))
            })
            .when(busy && app.engine_ui.ai_reply.is_none(), |box_el| {
                box_el.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .w_full()
                                .max_w(p.px(280.0))
                                .h(p.px(8.0))
                                .rounded(p.r(999.0))
                                .bg(p.edge)
                                .opacity(0.65),
                        )
                        .child(
                            div()
                                .w_full()
                                .max_w(p.px(190.0))
                                .h(p.px(8.0))
                                .rounded(p.r(999.0))
                                .bg(p.edge)
                                .opacity(0.42),
                        ),
                )
            })
            .into_any_element()
    })
}
