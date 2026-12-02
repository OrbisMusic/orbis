#[path = "au_plugins.rs"]
mod au_plugins;

use super::audio_hal::render_output_and_gear_cards;
use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{localize_dsp_preset, repeat_toast, t, tf};
use crate::peq_canvas::render_peq_canvas;
use crate::peq_controls::render_peq_controls;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div};
use orbis_types::{DspConfig, LoudnessNormMode, RepeatMode};

pub fn render_audio_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let (output_card, gear_card) = render_output_and_gear_cards(app, p, cx);

    let is_bypass = dsp.is_identity();
    let is_warm = dsp.preset_name == DspConfig::warm_late_night().preset_name;
    let is_ref = dsp.preset_name == DspConfig::studio_reference_eq().preset_name;
    let preset_ctrl = segment_group(
        vec![
            segment_btn("set-dsp-bypass", t(loc, "settings.dsp_bypass"), is_bypass, p, |a, _| a.apply_dsp(DspConfig::default()), cx),
            segment_btn(
                "set-dsp-warm",
                t(loc, "settings.dsp_warm"),
                is_warm && !is_bypass,
                p,
                |a, _| a.apply_dsp(a.session.dsp.with_eq_preset(DspConfig::warm_late_night())),
                cx,
            ),
            segment_btn(
                "set-dsp-ref",
                t(loc, "settings.dsp_ref"),
                is_ref && !is_bypass,
                p,
                |a, _| a.apply_dsp(a.session.dsp.with_eq_preset(DspConfig::studio_reference_eq())),
                cx,
            ),
        ],
        p,
    );

    let preamp_ctrl = div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(stepper_btn("set-pre-dec", "minus", t(loc, "tip.decrease"), p, |a| nudge_preamp(a, -0.5), cx))
        .child(
            div()
                .w(p.px(66.0))
                .flex()
                .justify_center()
                .text_size(p.text(12.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(format!("{:+.1} dB", dsp.preamp_db)),
        )
        .child(stepper_btn("set-pre-inc", "plus", t(loc, "tip.increase"), p, |a| nudge_preamp(a, 0.5), cx))
        .into_any_element();

    let (dither_desc, dither_ctrl) = super::headspace::render_dither_control(app, p, cx);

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
                    cx.notify();
                }))
        })
        .collect();

    let peq_row = div()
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
        .into_any_element();

    let r128 = dsp.loudness_norm;
    let r128_ctrl = segment_group(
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
    );

    let ir_active = app.audio.active_ir.clone();
    let ir_ctrl = div()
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
                        this.audio.load_ir(None);
                        this.notify_toast(t(loc, "settings.toast_ir_cleared"));
                        cx.notify();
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
                                let _ = entity.update(cx, |app, cx| {
                                    let loc = app.session.locale;
                                    if app.audio.load_ir(Some(path)) {
                                        app.toast_success(t(loc, "settings.toast_ir_loaded"));
                                    } else {
                                        app.toast_error(t(loc, "settings.toast_ir_missing"));
                                    }
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    }
                })),
        )
        .into_any_element();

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
                cx.notify();
            }))
            .into_any_element()
    })
    .collect();
    let ai_eq_ctrl = div().flex().items_center().gap(p.px(6.0)).children(ai_eq_chips).into_any_element();

    let dsp_card = section_card(
        t(loc, "settings.sec.dsp"),
        vec![
            setting_row(
                t(loc, "settings.dsp_preset"),
                tf(loc, "settings.dsp_active_preset", &[("name", localize_dsp_preset(loc, &dsp.preset_name))]),
                preset_ctrl,
                false,
                p,
            ),
            setting_row(t(loc, "settings.ai_eq_title"), tf(loc, "settings.ai_eq_desc", &[("engine", &app.active_ai_label())]), ai_eq_ctrl, false, p),
            setting_row(t(loc, "settings.preamp"), t(loc, "settings.preamp_desc"), preamp_ctrl, false, p),
            setting_row(t(loc, "settings.r128"), t(loc, "settings.r128_desc"), r128_ctrl, false, p),
            setting_row(t(loc, "settings.dither"), dither_desc, dither_ctrl, false, p),
            setting_row(t(loc, "settings.conv_ir"), t(loc, "settings.conv_ir_desc"), ir_ctrl, false, p),
            peq_row,
        ],
        p,
    );

    let shuf_sw = toggle_switch("set-shuffle", app.session.shuffle, p, |a, _| a.toggle_shuffle(), cx);
    let rep = app.session.repeat;
    let rep_ctrl = segment_group(
        vec![
            segment_btn("set-rep-off", t(loc, "settings.repeat_off"), rep == RepeatMode::Off, p, |a, _| set_repeat(a, RepeatMode::Off), cx),
            segment_btn("set-rep-all", t(loc, "settings.repeat_queue"), rep == RepeatMode::Queue, p, |a, _| set_repeat(a, RepeatMode::Queue), cx),
            segment_btn("set-rep-one", t(loc, "settings.repeat_one"), rep == RepeatMode::One, p, |a, _| set_repeat(a, RepeatMode::One), cx),
        ],
        p,
    );

    let xfade = dsp.crossfade_secs;
    let xfade_ctrl = segment_group(
        vec![
            segment_btn("set-xf-0", t(loc, "settings.r128_off"), xfade == 0, p, |a, _| set_crossfade(a, 0), cx),
            segment_btn("set-xf-3", "3s", xfade == 3, p, |a, _| set_crossfade(a, 3), cx),
            segment_btn("set-xf-6", "6s", xfade == 6, p, |a, _| set_crossfade(a, 6), cx),
        ],
        p,
    );

    let playback_card = section_card(
        t(loc, "settings.sec.playback"),
        vec![
            setting_row(t(loc, "settings.shuffle"), t(loc, "settings.shuffle_desc"), shuf_sw, false, p),
            setting_row(t(loc, "settings.repeat"), t(loc, "settings.repeat_desc"), rep_ctrl, false, p),
            setting_row(t(loc, "settings.crossfade"), t(loc, "settings.crossfade_desc"), xfade_ctrl, true, p),
        ],
        p,
    );

    let (hp_card, speaker_card) = super::audio_studio::render_studio_dsp_cards(app, p, cx);
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(output_card)
        .child(gear_card)
        .child(hp_card)
        .child(super::headspace::render_headspace_card(app, p, cx))
        .child(au_plugins::render_au_card(app, p, cx))
        .child(dsp_card)
        .child(speaker_card)
        .child(playback_card)
        .into_any_element()
}

fn stepper_btn(id: &'static str, ico: &'static str, tip: &'static str, p: Palette, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>) -> AnyElement {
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
            cx.notify();
        }))
        .into_any_element()
}

fn nudge_preamp(app: &mut OrbisApp, delta: f64) {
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

fn set_crossfade(app: &mut OrbisApp, secs: u8) {
    let mut cfg = app.session.dsp.clone();
    cfg.crossfade_secs = secs.min(10);
    app.apply_dsp_silent(cfg);
}

fn set_repeat(app: &mut OrbisApp, mode: RepeatMode) {
    app.session.repeat = mode;
    app.persist();
    app.notify_toast(repeat_toast(app.session.locale, mode));
}
