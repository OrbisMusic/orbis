use super::super::{segment_btn, segment_group};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::peq_canvas::render_peq_canvas;
use crate::peq_controls::render_peq_controls;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div};
use orbis_types::LoudnessNormMode;

pub(super) fn render_peq_row(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let sel_band = app.engine_ui.peq_selected_band.min(dsp.bands.len().saturating_sub(1));
    let band_chips: Vec<_> = dsp
        .bands
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let freq = if b.freq_hz >= 1000.0 { format!("{:.1}k", b.freq_hz / 1000.0) } else { format!("{:.0}", b.freq_hz) };
            let active = b.enabled && b.gain_db.abs() > 1e-6;
            let selected = i == sel_band;
            div()
                .id(("set-peq-b", i))
                .flex_1()
                .min_w(p.px(58.0))
                .py(p.px(7.0))
                .px(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(if selected || active { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if selected {
                    p.accent
                } else if active {
                    p.badge_border
                } else {
                    p.edge
                })
                .flex()
                .flex_col()
                .items_center()
                .cursor_pointer()
                .opacity(if b.enabled { 1.0 } else { 0.45 })
                .hover(|s| s.border_color(p.accent))
                .child(
                    div()
                        .text_size(p.text(10.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if selected || active { p.accent } else { p.subtle })
                        .child(format!("{} {freq}", b.kind.short_label())),
                )
                .child(div().mt(p.px(2.0)).text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!("{:+.1} dB", b.gain_db)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine_ui.peq_selected_band = i;
                    this.invalidate_each(Dirty::peq(), cx);
                }))
        })
        .collect();

    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.peq_bands")))
                .child(div().text_size(p.text(11.6)).text_color(p.muted).child(t(loc, "settings.peq_hint"))),
        )
        .child(render_peq_canvas(&dsp.bands, sel_band, app.audio.device_rate, p, cx))
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(band_chips))
        .child(render_peq_controls(app, p, cx))
        .into_any_element()
}

pub(super) fn render_r128_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let r128 = app.session.dsp.loudness_norm;
    segment_group(
        vec![
            segment_btn("set-r128-off", t(loc, "settings.r128_off"), r128 == LoudnessNormMode::Off, p, |a, _| set_loudness_norm(a, LoudnessNormMode::Off), cx),
            segment_btn(
                "set-r128-trk",
                t(loc, "settings.r128_track"),
                r128 == LoudnessNormMode::Track,
                p,
                |a, _| set_loudness_norm(a, LoudnessNormMode::Track),
                cx,
            ),
            segment_btn(
                "set-r128-alb",
                t(loc, "settings.r128_album"),
                r128 == LoudnessNormMode::Album,
                p,
                |a, _| set_loudness_norm(a, LoudnessNormMode::Album),
                cx,
            ),
        ],
        p,
    )
}

pub(super) fn render_ir_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let ir_active = app.audio.active_ir.clone();
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(
            div()
                .max_w(p.px(220.0))
                .text_size(p.text(11.6))
                .text_color(p.subtle)
                .truncate()
                .child(ir_active.clone().unwrap_or_else(|| t(loc, "settings.ir_bypass").into())),
        )
        .child(
            div()
                .id("set-ir-clear")
                .h(p.px(28.0))
                .px(p.px(10.0))
                .rounded(p.r(8.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .text_size(p.text(11.5))
                .text_color(p.ink)
                .child(t(loc, if ir_active.is_some() { "settings.ir_clear" } else { "settings.ir_load" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let loc = this.session.locale;
                    if this.audio.active_ir.is_some() {
                        this.audio.load_ir(None, |_, _, _| {});
                        this.notify_toast(t(loc, "settings.toast_ir_cleared"));
                        this.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
                    } else {
                        let rx = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some(t(loc, "settings.ir_pick_prompt").into()),
                        });
                        cx.spawn(async move |entity, cx| {
                            if let Ok(Ok(Some(paths))) = rx.await
                                && let Some(path) = paths.into_iter().next()
                            {
                                let _ = entity.update(cx, |app, _| {
                                    app.audio.load_ir(Some(path), |app, ok, _| {
                                        let loc = app.session.locale;
                                        if ok {
                                            app.toast_success(t(loc, "settings.toast_ir_loaded"));
                                        } else {
                                            app.toast_error(t(loc, "settings.toast_ir_missing"));
                                        }
                                    });
                                });
                            }
                        })
                        .detach();
                    }
                })),
        )
        .into_any_element()
}

pub(super) fn render_ai_eq_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let ai_eq_chips: Vec<AnyElement> = [
        ("set-ai-eq-hd650", "HD 650 Harman", "Calibrate 5-band 64-bit PEQ for Sennheiser HD 650 to Harman target with safe anti-clip preamp and apply_dsp"),
        ("set-ai-eq-warm", t(loc, "settings.ai_eq_warm"), "Calibrate a warm, intimate late-night 5-band PEQ with gentle bass warmth, smooth 3.6kHz presence, crossfeed on, and safe negative preamp via apply_dsp"),
        ("set-ai-eq-vocal", t(loc, "settings.ai_eq_vocal"), "Calibrate a 5-band PEQ emphasizing midrange vocal clarity and acoustic air with safe negative preamp via apply_dsp"),
    ]
    .into_iter()
    .map(|(id, label, prompt)| {
        div()
            .id(id)
            .h(p.px(28.0)).px(p.px(10.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
            .child(icon_svg("sparkles", 11.5 * p.m.zoom, p.accent))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.ask_ai_with_prompt(prompt.to_string(), false, cx);
                this.invalidate_each(
                    [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Toast],
                    cx,
                );
            }))
            .into_any_element()
    })
    .collect();
    div().flex().items_center().gap(p.px(6.0)).children(ai_eq_chips).into_any_element()
}

pub(super) fn stepper_btn(
    id: &'static str,
    ico: &'static str,
    tip: &'static str,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .icon_tip(tip, p)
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
            this.invalidate_each(crate::region_views::Dirty::settings(), cx);
            this.invalidate(crate::region_views::Dirty::Fidelity, cx);
        }))
        .into_any_element()
}

pub(super) fn nudge_preamp(app: &mut OrbisApp, delta: f64) {
    let mut cfg = app.session.dsp.clone();
    cfg.preamp_db = (((cfg.preamp_db + delta) * 2.0).round() / 2.0).clamp(-24.0, 0.0);
    cfg.preset_name = "Custom Matrix".into();
    app.apply_dsp_silent(cfg);
}

fn set_loudness_norm(app: &mut OrbisApp, mode: LoudnessNormMode) {
    let mut cfg = app.session.dsp.clone();
    cfg.loudness_norm = mode;
    app.apply_dsp_silent(cfg);
}
