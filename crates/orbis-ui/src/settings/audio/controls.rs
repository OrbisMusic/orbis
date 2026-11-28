use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_preamp_ctrl(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let dsp = &app.session.dsp;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let preamp_ctrl = div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(stepper_btn(
            "set-pre-dec",
            "minus",
            p,
            |a| nudge_preamp(a, -0.5),
            cx,
        ))
        .child(
            div()
                .w(p.px(66.0))
                .flex()
                .justify_center()
                .font_family(mono.clone())
                .text_size(p.text(12.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(format!("{:+.1} dB", dsp.preamp_db)),
        )
        .child(stepper_btn(
            "set-pre-inc",
            "plus",
            p,
            |a| nudge_preamp(a, 0.5),
            cx,
        ))
        .into_any_element();
    preamp_ctrl
}

pub(super) fn render_ai_eq_ctrl(p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let z = p.m.zoom;
    let ai_eq_chips: Vec<AnyElement> = [
        ("set-ai-eq-hd650", "HD 650 Harman", "Calibrate 5-band 64-bit PEQ for Sennheiser HD 650 to Harman target with safe anti-clip preamp and apply_dsp"),
        ("set-ai-eq-warm", "Warm Late-Night", "Calibrate a warm, intimate late-night 5-band PEQ with gentle bass warmth, smooth 3.6kHz presence, crossfeed on, and safe negative preamp via apply_dsp"),
        ("set-ai-eq-vocal", "Vocal Clarity", "Calibrate a 5-band PEQ emphasizing midrange vocal clarity and acoustic air with safe negative preamp via apply_dsp"),
    ]
    .into_iter()
    .map(|(id, label, prompt)| {
        div()
            .id(id)
            .h(p.px(28.0)).px(p.px(10.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
            .child(icon_svg("sparkles", 11.5 * z, p.accent))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.ask_ai_with_prompt(prompt.to_string(), false, cx);
                cx.notify();
            }))
            .into_any_element()
    })
    .collect();
    let ai_eq_ctrl = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .children(ai_eq_chips)
        .into_any_element();
    ai_eq_ctrl
}

fn stepper_btn(
    id: &'static str,
    ico: &'static str,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .size(p.px(28.0))
        .rounded(p.r(8.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg(ico, 13.0 * p.m.zoom, p.ink))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}

fn nudge_preamp(app: &mut OrbisApp, delta: f64) {
    let mut cfg = app.session.dsp.clone();
    let next = ((cfg.preamp_db + delta) * 2.0).round() / 2.0;
    cfg.preamp_db = next.clamp(-24.0, 0.0);
    cfg.preset_name = "Custom Matrix".into();
    app.apply_dsp_silent(cfg);
}
