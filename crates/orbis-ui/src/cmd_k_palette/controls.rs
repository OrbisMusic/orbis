use crate::assets::icon_svg;
use crate::i18n;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::*,
};

pub(super) fn render_ask_ai_btn(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Stateful<Div> {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let busy = app.engine_ui.ai_busy;
    div()
        .id("cmdk-ask-ai")
        .h(p.px(30.0))
        .px(p.px(if busy { 10.0 } else { 12.0 }))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .opacity(if busy { 0.68 } else { 1.0 })
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .text_size(p.text(11.8))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon_svg("sparkles", 12.5 * z, p.primary_ink))
        .when(!busy, |el| el.child(i18n::t(loc, "cmdk.ask_ai")))
        .on_click(cx.listener(|this, _, _, cx| {
            let prompt = this.input_text.clone();
            this.dispatch_ai_prompt(prompt, cx);
            cx.notify();
        }))
}

pub(super) fn render_voice_btn(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Stateful<Div> {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let listening = app.engine_ui.voice_listening;
    div()
        .id("cmdk-voice-ptt")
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
        .child(icon_svg("audio-lines", 13.0 * z, p.accent))
        .when(listening, |el| el.child(i18n::t(loc, "cmdk.voice_stop")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_voice_ptt(cx);
            cx.notify();
        }))
}

pub(super) fn render_engine_badge(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Stateful<Div> {
    let z = p.m.zoom;
    div()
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
        .child(icon_svg("sparkles", 11.0 * z, p.accent))
        .child(
            div()
                .max_w(p.px(170.0))
                .text_size(p.text(10.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent)
                .truncate()
                .child(app.active_ai_label()),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_settings();
            this.settings_tab = SettingsTab::AiEngine;
            this.scan_ai_engines(false, cx);
            cx.notify();
        }))
}

pub(super) fn render_quick_chips(
    p: Palette,
    loc: orbis_types::LocaleId,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let z = p.m.zoom;
    [
        ("cmdk-q-curate", "cmdk.chip_curate", "Curate a relaxed late-night listening flow from my library without interrupting playback"),
        ("cmdk-q-eq", "cmdk.chip_eq", "Calibrate a warm, low-fatigue 5-band PEQ with safe negative preamp headroom for late-night listening"),
        ("cmdk-q-sig", "cmdk.chip_signal", "Explain my current audio signal path, sample rate, DSP settings, and suggest any audiophile improvement"),
        ("cmdk-q-radio", "cmdk.chip_radio", "Start Orbit Radio with 10 tracks matching the acoustic mood of the current track"),
    ].into_iter().map(|(id, label_key, prompt)| {
        div().id(id).h(p.px(26.0)).px(p.px(10.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.2)).text_color(p.subtle).child(icon_svg("sparkles", 10.5 * z, p.accent)).child(i18n::t(loc, label_key))
            .on_click(cx.listener(move |this, _, _, cx| { this.input_text = prompt.to_string(); this.dispatch_ai_prompt(prompt.to_string(), cx); cx.notify(); }))
            .into_any_element()
    }).collect()
}
