use super::audio_hal::render_output_and_gear_cards;
use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::i18n::{localize_dsp_preset, t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use orbis_types::{DspConfig, LoudnessNormMode};

mod controls;
mod peq_ir;
mod playback;

pub fn render_audio_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let (output_card, gear_card) = render_output_and_gear_cards(app, p, cx);

    let is_bypass = dsp.is_identity();
    let is_warm = dsp.preset_name == DspConfig::warm_late_night().preset_name;
    let is_ref = dsp.preset_name == DspConfig::studio_reference_eq().preset_name;
    let preset_ctrl = segment_group(
        vec![
            segment_btn(
                "set-dsp-bypass",
                t(loc, "settings.dsp_bypass"),
                is_bypass,
                p,
                |a, _| a.apply_dsp(DspConfig::default()),
                cx,
            ),
            segment_btn(
                "set-dsp-warm",
                t(loc, "settings.dsp_warm"),
                is_warm && !is_bypass,
                p,
                |a, _| a.apply_dsp(DspConfig::warm_late_night()),
                cx,
            ),
            segment_btn(
                "set-dsp-ref",
                t(loc, "settings.dsp_ref"),
                is_ref && !is_bypass,
                p,
                |a, _| a.apply_dsp(DspConfig::studio_reference_eq()),
                cx,
            ),
        ],
        p,
    );

    let preamp_ctrl = controls::render_preamp_ctrl(app, p, cx);

    let xfeed_sw = toggle_switch(
        "set-xfeed",
        dsp.crossfeed_enabled,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.crossfeed_enabled = !cfg.crossfeed_enabled;
            cfg.preset_name = "Custom Matrix".into();
            a.apply_dsp_silent(cfg);
        },
        cx,
    );

    let dither_sw = toggle_switch(
        "set-dither",
        dsp.dither_24bit,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.dither_24bit = !cfg.dither_24bit;
            cfg.preset_name = "Custom Matrix".into();
            a.apply_dsp_silent(cfg);
        },
        cx,
    );

    let peq_row = peq_ir::render_peq_row(app, p, cx);

    let r128 = dsp.loudness_norm;
    let r128_ctrl = segment_group(
        vec![
            segment_btn(
                "set-r128-off",
                t(loc, "settings.r128_off"),
                r128 == LoudnessNormMode::Off,
                p,
                |a, _| set_loudness_norm(a, LoudnessNormMode::Off),
                cx,
            ),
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

    let ir_ctrl = peq_ir::render_ir_ctrl(app, p, cx);

    let ai_eq_ctrl = controls::render_ai_eq_ctrl(p, cx);

    let dsp_card = section_card(
        t(loc, "settings.sec.dsp"),
        vec![
            setting_row(
                t(loc, "settings.dsp_preset"),
                tf(
                    loc,
                    "settings.dsp_active_preset",
                    &[("name", localize_dsp_preset(loc, &dsp.preset_name))],
                ),
                preset_ctrl,
                false,
                p,
            ),
            setting_row(
                "AI Acoustic Calibrator",
                format!("Generate safe 64-bit PEQ via {}", app.active_ai_label()),
                ai_eq_ctrl,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.preamp"),
                t(loc, "settings.preamp_desc"),
                preamp_ctrl,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.r128"),
                t(loc, "settings.r128_desc"),
                r128_ctrl,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.crossfeed"),
                t(loc, "settings.crossfeed_desc"),
                xfeed_sw,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.dither"),
                t(loc, "settings.dither_desc"),
                dither_sw,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.conv_ir"),
                t(loc, "settings.conv_ir_desc"),
                ir_ctrl,
                false,
                p,
            ),
            peq_row,
        ],
        p,
    );

    let playback_card = playback::render_playback_card(app, p, cx);

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(output_card)
        .child(gear_card)
        .child(dsp_card)
        .child(playback_card)
        .into_any_element()
}

fn set_loudness_norm(app: &mut OrbisApp, mode: LoudnessNormMode) {
    let mut cfg = app.session.dsp.clone();
    cfg.loudness_norm = mode;
    app.apply_dsp_silent(cfg);
}
