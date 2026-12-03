mod dsp_rows;

use super::au_plugins;
use super::audio_hal::render_output_and_gear_cards;
use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{localize_dsp_preset, repeat_toast, t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use dsp_rows::{nudge_preamp, render_ir_control, render_peq_row, render_r128_control, stepper_btn};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::{DspConfig, RepeatMode};

pub fn render_audio_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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

    let mut dsp_rows = vec![setting_row(
        t(loc, "settings.dsp_preset"),
        tf(loc, "settings.dsp_active_preset", &[("name", localize_dsp_preset(loc, &dsp.preset_name))]),
        preset_ctrl,
        false,
        p,
    )];
    if app.is_ai_configured() || app.engine_ui.ai_busy {
        dsp_rows.push(setting_row(
            t(loc, "settings.ai_eq_title"),
            tf(loc, "settings.ai_eq_desc", &[("engine", &app.active_ai_label())]),
            render_ai_eq_control(app, p, cx),
            false,
            p,
        ));
    }
    dsp_rows.extend([
        setting_row(t(loc, "settings.preamp"), t(loc, "settings.preamp_desc"), preamp_ctrl, false, p),
        setting_row(t(loc, "settings.r128"), t(loc, "settings.r128_desc"), render_r128_control(app, p, cx), false, p),
        setting_row(t(loc, "settings.dither"), dither_desc, dither_ctrl, false, p),
        setting_row(t(loc, "settings.conv_ir"), t(loc, "settings.conv_ir_desc"), render_ir_control(app, p, cx), false, p),
        render_peq_row(app, p, cx),
    ]);
    let dsp_card = section_card(t(loc, "settings.sec.dsp"), dsp_rows, p);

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

fn render_ai_eq_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    if app.engine_ui.ai_busy {
        return div()
            .id("set-ai-eq-stop")
            .h(p.px(28.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .text_size(p.text(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(icon_svg("stop-fill", 11.0 * p.m.zoom, p.accent))
            .child(t(loc, "radio.stop"))
            .on_click(cx.listener(|this, _, _, cx| this.stop_ai_prompt(cx)))
            .into_any_element();
    }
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
                this.invalidate_each([crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Toast], cx);
            }))
            .into_any_element()
    })
    .collect();
    div().flex().items_center().gap(p.px(6.0)).children(ai_eq_chips).into_any_element()
}
