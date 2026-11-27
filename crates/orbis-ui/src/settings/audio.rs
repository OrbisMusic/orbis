use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_types::{DspConfig, RepeatMode, VolumeMode};

pub fn render_audio_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let dev_rate = format!("{:.1}", f64::from(app.audio.device_rate) / 1000.0);
    let badge = app
        .current_track()
        .map(|tr| app.audio.build_ledger(tr, dsp, app.session.volume_mode, app.session.volume).derive_tier().badge())
        .unwrap_or("LOSSLESS");

    let signal_btn = div()
        .id("set-open-signal")
        .h(px(32.0)).px(px(13.0)).rounded(px(999.0))
        .bg(p.badge_bg).border_1().border_color(p.badge_border)
        .flex().items_center().gap(px(6.0)).cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("audio-lines", 13.5, p.accent))
        .child(div().text_size(px(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "modal.fidelity_title")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.modal = Some(ModalKind::FidelityLedger);
            cx.notify();
        }));

    let device_row = div()
        .w_full().px(px(16.0)).py(px(14.0)).border_b_1().border_color(p.row_border)
        .flex().items_center().justify_between().gap(px(14.0))
        .child(
            div()
                .flex_1().min_w(px(0.0)).flex().items_center().gap(px(12.0))
                .child(div().size(px(36.0)).rounded(px(10.0)).bg(Rgba { a: 0.14, ..p.accent }).flex().items_center().justify_center().flex_shrink_0().child(icon_svg("speaker", 18.0, p.accent)))
                .child(
                    div()
                        .flex_1().min_w(px(0.0)).flex().flex_col()
                        .child(div().text_size(px(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(app.audio.device_name.clone()))
                        .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).child(format!("CoreAudio HAL · {dev_rate} kHz · {badge}"))),
                ),
        )
        .child(signal_btn)
        .into_any_element();

    let vm = app.session.volume_mode;
    let vol_ctrl = segment_group(
        vec![
            segment_btn("set-vm-dsp", t(loc, "settings.vol_dsp"), vm == VolumeMode::Dsp64Bit, p, |a, _| set_vol_mode(a, VolumeMode::Dsp64Bit), cx),
            segment_btn("set-vm-hw", t(loc, "settings.vol_hw"), vm == VolumeMode::DeviceHardware, p, |a, _| set_vol_mode(a, VolumeMode::DeviceHardware), cx),
            segment_btn("set-vm-fix", t(loc, "settings.vol_fixed"), vm == VolumeMode::Fixed, p, |a, _| set_vol_mode(a, VolumeMode::Fixed), cx),
        ],
        p,
    );

    let output_card = section_card(
        t(loc, "settings.sec.output"),
        vec![
            device_row,
            setting_row(t(loc, "settings.vol_mode"), t(loc, "settings.vol_mode_desc"), vol_ctrl, true, p),
        ],
        p,
    );

    let is_bypass = dsp.is_identity();
    let is_warm = !is_bypass && dsp.preset_name == DspConfig::warm_late_night().preset_name;
    let is_ref = !is_bypass && dsp.preset_name == DspConfig::studio_reference_eq().preset_name;
    let preset_ctrl = segment_group(
        vec![
            segment_btn("set-dsp-bypass", t(loc, "settings.dsp_bypass"), is_bypass, p, |a, _| a.apply_dsp(DspConfig::default()), cx),
            segment_btn("set-dsp-warm", t(loc, "settings.dsp_warm"), is_warm, p, |a, _| a.apply_dsp(DspConfig::warm_late_night()), cx),
            segment_btn("set-dsp-ref", t(loc, "settings.dsp_ref"), is_ref, p, |a, _| a.apply_dsp(DspConfig::studio_reference_eq()), cx),
        ],
        p,
    );

    let preamp_ctrl = div()
        .flex().items_center().gap(px(8.0))
        .child(stepper_btn("set-pre-dec", "minus", p, |a| nudge_preamp(a, -0.5), cx))
        .child(div().w(px(66.0)).flex().justify_center().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(format!("{:+.1} dB", dsp.preamp_db)))
        .child(stepper_btn("set-pre-inc", "plus", p, |a| nudge_preamp(a, 0.5), cx))
        .into_any_element();

    let xfeed_sw = toggle_switch("set-xfeed", dsp.crossfeed_enabled, p, |a, _| {
        a.session.dsp.crossfeed_enabled = !a.session.dsp.crossfeed_enabled;
        apply_custom_dsp(a);
    }, cx);

    let dither_sw = toggle_switch("set-dither", dsp.dither_24bit, p, |a, _| {
        a.session.dsp.dither_24bit = !a.session.dsp.dither_24bit;
        apply_custom_dsp(a);
    }, cx);

    let band_chips: Vec<_> = dsp
        .bands
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let freq = if b.freq_hz >= 1000.0 { format!("{:.1}k", b.freq_hz / 1000.0) } else { format!("{:.0}", b.freq_hz) };
            let active = b.enabled && b.gain_db.abs() > 1e-6;
            div()
                .id(("set-peq-b", i))
                .flex_1().py(px(8.0)).px(px(8.0)).rounded(px(9.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border_1().border_color(if active { p.accent } else { p.edge })
                .flex().flex_col().items_center().cursor_pointer()
                .opacity(if b.enabled { 1.0 } else { 0.45 })
                .hover(|s| s.border_color(p.accent))
                .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(if active { p.accent } else { p.subtle }).child(format!("{freq} Hz")))
                .child(div().mt(px(2.0)).text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!("{:+.1} dB", b.gain_db)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(band) = this.session.dsp.bands.get_mut(i) {
                        band.enabled = !band.enabled;
                        apply_custom_dsp(this);
                        cx.notify();
                    }
                }))
        })
        .collect();

    let peq_row = div()
        .w_full().px(px(16.0)).py(px(13.0)).flex().flex_col().gap(px(9.0))
        .child(
            div()
                .flex().items_center().justify_between()
                .child(div().text_size(px(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "settings.peq_bands")))
                .child(div().text_size(px(11.6)).text_color(p.muted).child(t(loc, "settings.peq_hint"))),
        )
        .child(div().flex().gap(px(8.0)).children(band_chips))
        .into_any_element();

    let dsp_card = section_card(
        t(loc, "settings.sec.dsp"),
        vec![
            setting_row(t(loc, "settings.dsp_preset"), tf(loc, "settings.dsp_active_preset", &[("name", &dsp.preset_name)]), preset_ctrl, false, p),
            setting_row(t(loc, "settings.preamp"), t(loc, "settings.preamp_desc"), preamp_ctrl, false, p),
            setting_row(t(loc, "settings.crossfeed"), t(loc, "settings.crossfeed_desc"), xfeed_sw, false, p),
            setting_row(t(loc, "settings.dither"), t(loc, "settings.dither_desc"), dither_sw, false, p),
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

    let playback_card = section_card(
        t(loc, "settings.sec.playback"),
        vec![
            setting_row(t(loc, "settings.shuffle"), t(loc, "settings.shuffle_desc"), shuf_sw, false, p),
            setting_row(t(loc, "settings.repeat"), t(loc, "settings.repeat_desc"), rep_ctrl, true, p),
        ],
        p,
    );

    div().flex().flex_col().gap(px(20.0)).child(output_card).child(dsp_card).child(playback_card).into_any_element()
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
        .size(px(28.0)).rounded(px(8.0)).bg(p.canvas).border_1().border_color(p.edge)
        .flex().items_center().justify_center().cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg(ico, 13.0, p.ink))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}

fn apply_custom_dsp(app: &mut OrbisApp) {
    app.session.dsp.preset_name = "Custom Matrix".into();
    app.sync_audio_dsp();
    app.persist();
}

fn set_vol_mode(app: &mut OrbisApp, mode: VolumeMode) {
    app.session.volume_mode = mode;
    app.sync_audio_dsp();
    app.persist();
}

fn nudge_preamp(app: &mut OrbisApp, delta: f64) {
    let next = ((app.session.dsp.preamp_db + delta) * 2.0).round() / 2.0;
    app.session.dsp.preamp_db = next.clamp(-12.0, 6.0);
    apply_custom_dsp(app);
}

fn set_repeat(app: &mut OrbisApp, mode: RepeatMode) {
    app.session.repeat = mode;
    app.persist();
    app.notify_toast(mode.label());
}
