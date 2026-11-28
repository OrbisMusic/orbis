use crate::i18n;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*};

mod ai_card;
mod controls;
mod results;
mod slash;

use ai_card::{render_ai_card, render_prev_turns};
use controls::{render_ask_ai_btn, render_engine_badge, render_quick_chips, render_voice_btn};
use results::render_result_rows;

/// 3-Tier `Cmd+K` Sonic Assistant + live `Tantivy` fuzzy search + isolated Voice PTT palette.
pub fn render_cmd_k_body(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let (q, loc) = (app.input_text.trim().to_lowercase(), app.session.locale);
    let is_slash = q.starts_with('/');

    let rows = render_result_rows(&q, is_slash, app, p, cx);
    let ask_ai_btn = render_ask_ai_btn(app, p, cx);
    let voice_btn = render_voice_btn(app, p, cx);
    let engine_badge = render_engine_badge(app, p, cx);
    let quick_chips = render_quick_chips(p, loc, cx);
    let prev_turns = render_prev_turns(app, p);
    let ai_card = render_ai_card(app, p);

    let body = div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(9.0))
                .rounded(p.r(10.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(13.8))
                        .text_color(if app.input_text.is_empty() {
                            p.muted
                        } else {
                            p.ink
                        })
                        .truncate()
                        .child(if app.input_text.is_empty() {
                            i18n::t(loc, "modal.search_input").into()
                        } else {
                            app.input_text.clone()
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .child(voice_btn)
                        .child(ask_ai_btn),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(180.0))
                        .flex()
                        .flex_wrap()
                        .gap(p.px(6.0))
                        .children(quick_chips),
                )
                .child(engine_badge),
        )
        .when_some(ai_card, |el, card| el.child(card))
        .when(!prev_turns.is_empty(), |el| {
            el.child(div().flex().flex_col().gap(p.px(4.0)).children(prev_turns))
        })
        .children(rows)
        .into_any_element();
    (i18n::t(loc, "cmdk.title").into(), body)
}
