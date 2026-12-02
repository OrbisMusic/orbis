use crate::ai_actions::compact_ai_preview;
use crate::assets::render_spinner;
use crate::i18n;
use crate::markdown::render_markdown;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};

/// The two turns before the last one; a click shows that answer again.
pub(super) fn render_prev_turns(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    app.engine_ui
        .ai_history
        .iter()
        .rev()
        .skip(1)
        .take(2)
        .enumerate()
        .map(|(i, (q_txt, a_txt))| {
            let (q_click, a_click) = (q_txt.clone(), a_txt.clone());
            div()
                .id(("cmdk-hist", i))
                .w_full()
                .min_w(p.px(0.0))
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(
                    div()
                        .w_full()
                        .min_w(p.px(0.0))
                        .text_size(p.text(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(format!("> {}", compact_ai_preview(q_txt, 82))),
                )
                .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(11.2)).text_color(p.muted).child(compact_ai_preview(a_txt, 118)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.input_text = q_click.clone();
                    this.engine_ui.ai_reply = Some(a_click.clone());
                    this.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                }))
                .into_any_element()
        })
        .collect()
}

/// The answer streaming in, or a placeholder while the assistant thinks.
pub(super) fn render_ai_card(app: &OrbisApp, busy: bool, anim_secs: f32, p: Palette) -> Option<AnyElement> {
    let loc = app.session.locale;
    (busy || app.engine_ui.ai_reply.is_some()).then(|| {
        let lbl = app.engine_ui.ai_stream_backend.clone().unwrap_or_else(|| app.active_ai_label());
        let elapsed_s = app.engine_ui.ai_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let status = if app.engine_ui.ai_actions_pending {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.applying_actions"))
        } else if app.engine_ui.ai_reply.is_some() {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.streaming"))
        } else if elapsed_s > 0 {
            format!("{lbl} · {} ({elapsed_s}s)", i18n::t(loc, "cmdk.thinking"))
        } else {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.thinking"))
        };
        div()
            .w_full()
            .min_w(p.px(0.0))
            .px(p.px(14.0))
            .py(p.px(12.0))
            .rounded(p.r(12.0))
            .bg(p.active_bg)
            .border(p.bw())
            .border_color(if busy { p.accent } else { p.badge_border })
            .flex()
            .flex_col()
            .gap(p.px(9.0))
            .when(busy, |box_el| {
                box_el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .child(render_spinner(13.5, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(status)),
                )
            })
            .when_some(app.engine_ui.ai_reply.as_deref(), |box_el, reply| box_el.child(render_markdown(reply, p)))
            .when(busy && app.engine_ui.ai_reply.is_none(), |box_el| {
                let bar = |w: f32, ph: f32| {
                    let a = 0.20 + 0.24 * (0.5 + 0.5 * (anim_secs * 3.4 - ph).sin());
                    div().w_full().max_w(p.px(w)).h(p.px(9.0)).rounded(p.r(999.0)).bg(Rgba { a, ..p.subtle })
                };
                box_el.child(div().w_full().flex().flex_col().gap(p.px(7.0)).child(bar(340.0, 0.0)).child(bar(265.0, 0.7)).child(bar(185.0, 1.4)))
            })
            .into_any_element()
    })
}
