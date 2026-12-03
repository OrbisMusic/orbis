//! The Cmd+K assistant around the search rows: the input with voice and Ask AI, quick prompts, the AI engine,
//! the answer card and the last turns.

use super::ai_card::{render_ai_card, render_prev_turns};
use crate::assets::icon_svg;
use crate::i18n;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(super) fn render_cmd_k_panel(app: &OrbisApp, rows: Vec<AnyElement>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let ai_ready = app.is_ai_configured();
    let busy = app.engine_ui.ai_busy;
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ask_ai_btn = (ai_ready || busy).then(|| {
        div()
            .id("cmdk-ask-ai")
            .h(p.px(30.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .bg(p.primary_btn)
            .text_color(p.primary_ink)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .text_size(p.text(11.8))
            .font_weight(FontWeight::SEMIBOLD)
            .child(if busy {
                icon_svg("stop-fill", 11.5 * p.m.zoom, p.primary_ink).into_any_element()
            } else {
                icon_svg("sparkles", 12.5 * p.m.zoom, p.primary_ink).into_any_element()
            })
            .child(if busy { i18n::t(loc, "radio.stop") } else { i18n::t(loc, "cmdk.ask_ai") })
            .on_click(cx.listener(|this, _, _, cx| {
                if this.engine_ui.ai_busy {
                    this.stop_ai_prompt(cx);
                } else {
                    let prompt = this.input_text.clone();
                    this.dispatch_ai_prompt(prompt, cx);
                }
            }))
    });

    let listening = app.engine_ui.voice_listening;
    let voice_btn = div()
        .id("cmdk-voice-ptt")
        .when(!listening, |el| el.icon_tip(i18n::t(loc, "cmdk.voice_ptt"), p))
        .h(p.px(30.0))
        .when(!listening, |el| el.w(p.px(30.0)))
        .when(listening, |el| el.px(p.px(10.0)))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if listening { p.accent } else { p.edge })
        .bg(if listening { p.active_bg } else { p.canvas })
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .text_size(p.text(11.4))
        .text_color(p.ink)
        .child(icon_svg("audio-lines", 13.0 * p.m.zoom, p.accent))
        .when(listening, |el| el.child(i18n::t(loc, "cmdk.voice_stop")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_voice_ptt(cx);
            this.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::Toast], cx);
        }));

    let engine_badge = div()
        .id("cmdk-ai-engine-pill")
        .flex_shrink_0()
        .h(p.px(26.0))
        .px(p.px(9.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("sparkles", 11.0 * p.m.zoom, p.accent))
        .child(div().max_w(p.px(170.0)).text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).truncate().child(app.active_ai_label()))
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_settings();
            this.settings_tab = SettingsTab::AiEngine;
            this.scan_ai_engines(false, cx);
            this.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), cx);
            this.invalidate_each(crate::region_views::Dirty::settings(), cx);
        }));

    let quick_chips: Vec<AnyElement> = [
        ("cmdk-q-curate", "cmdk.chip_curate", "Curate a relaxed late-night listening flow from my library without interrupting playback"),
        ("cmdk-q-eq", "cmdk.chip_eq", "Calibrate a warm, low-fatigue 5-band PEQ with safe negative preamp headroom for late-night listening"),
        ("cmdk-q-sig", "cmdk.chip_signal", "Explain my current audio signal path, sample rate, DSP settings, and suggest any audiophile improvement"),
        ("cmdk-q-radio", "cmdk.chip_radio", "Start Orbit Radio with 10 tracks matching the acoustic mood of the current track"),
    ]
    .into_iter()
    .map(|(id, label_key, prompt)| {
        div()
            .id(id)
            .h(p.px(26.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.2))
            .text_color(p.subtle)
            .child(icon_svg("sparkles", 10.5 * p.m.zoom, p.accent))
            .child(i18n::t(loc, label_key))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.engine_ui.ai_busy {
                    return;
                }
                this.input_text = prompt.to_string();
                this.dispatch_ai_prompt(prompt.to_string(), cx);
                this.invalidate(Dirty::Layer(LayerKind::Modal), cx);
            }))
            .into_any_element()
    })
    .collect();

    let prev_turns = render_prev_turns(app, p, cx);
    let ai_card = render_ai_card(app, busy, anim_secs, p);

    div()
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
                .child(crate::text_field::field_text(&app.input_text, i18n::t(loc, "modal.search_input"), true, 15.0, p).text_size(p.text(13.8)))
                .child(div().flex_shrink_0().flex().items_center().gap(p.px(6.0)).child(voice_btn).children(ask_ai_btn)),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .when(ai_ready, |el| el.child(div().flex_1().min_w(p.px(180.0)).flex().flex_wrap().gap(p.px(6.0)).children(quick_chips)))
                .child(engine_badge),
        )
        .when_some(ai_card, |el, card| el.child(card))
        .when(!prev_turns.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(5.0))
                    .child(div().text_size(p.text(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(i18n::t(loc, "cmdk.recent")))
                    .children(prev_turns),
            )
        })
        .children(rows)
        .into_any_element()
}
