mod gear;

use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{t, tier_badge};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gear::{render_gear_card, set_resync, set_sdm, set_upsample, set_vol_mode};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div};
use orbis_types::{DsdModulatorMode, UpsampleMode, VolumeMode};

pub(super) fn render_output_and_gear_cards(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (AnyElement, AnyElement) {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let target = app.audio.current_target();
    let dev_rate = format!("{:.1}", f64::from(app.audio.device_rate) / 1000.0);
    let badge = app
        .current_track()
        .map(|tr| tier_badge(loc, app.audio.build_ledger(tr, dsp, app.session.volume_mode, app.session.volume).derive_tier()))
        .unwrap_or_else(|| t(loc, "signal.tier.bit_perfect"));

    let signal_btn = div()
        .id("set-open-signal")
        .h(p.px(32.0))
        .px(p.px(13.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("audio-lines", 13.5 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "modal.fidelity_title")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.modal = Some(ModalKind::FidelityLedger);
            this.invalidate_each(Dirty::modal(), cx);
        }));

    let device_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(14.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(
                    div()
                        .size(p.px(36.0))
                        .rounded(p.r(10.0))
                        .bg(Rgba { a: 0.14, ..p.accent })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("speaker", 18.0 * p.m.zoom, p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(app.audio.device_name.clone()),
                        )
                        .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(format!(
                            "CoreAudio HAL · {dev_rate} kHz · {badge} · {} {}ms{}",
                            t(loc, "signal.resync"),
                            target.resync_delay_ms,
                            if target.integer_mode { format!(" · {}", t(loc, "signal.integer")) } else { String::new() }
                        ))),
                ),
        )
        .child(signal_btn)
        .into_any_element();

    let vol_mode = app.session.volume_mode;
    let vol_ctrl = segment_group(
        vec![
            segment_btn("set-vm-dsp", t(loc, "settings.vol_dsp"), vol_mode == VolumeMode::Dsp64Bit, p, |a, _| set_vol_mode(a, VolumeMode::Dsp64Bit), cx),
            segment_btn(
                "set-vm-hw",
                t(loc, "settings.vol_hw"),
                vol_mode == VolumeMode::DeviceHardware,
                p,
                |a, _| set_vol_mode(a, VolumeMode::DeviceHardware),
                cx,
            ),
            segment_btn("set-vm-fix", t(loc, "settings.vol_fixed"), vol_mode == VolumeMode::Fixed, p, |a, _| set_vol_mode(a, VolumeMode::Fixed), cx),
        ],
        p,
    );

    let hog_sw = toggle_switch(
        "set-hog-mode",
        app.exclusive_mode,
        p,
        |a, _| {
            let want = !a.exclusive_mode;
            let uid = a.audio.current_target().uid;
            let delay = a.resync_delay_ms;
            let loc = a.session.locale;
            if a.remote_bridge.is_remote_client() {
                a.exclusive_mode = want;
                a.remote_bridge.send_async(orbis_types::OrbisCommand::SelectTarget { uid, exclusive: want, resync_delay_ms: delay });
                a.notify_toast(t(loc, if want { "settings.toast_remote_exclusive" } else { "settings.toast_remote_shared" }));
            } else {
                a.audio.select_target(&uid, want, delay, move |a, info, _| {
                    a.exclusive_mode = info.exclusive_hog;
                    if want && !info.exclusive_hog {
                        a.toast_error(t(loc, "settings.toast_hog_denied"));
                    } else if info.exclusive_hog {
                        a.toast_success(t(loc, "settings.toast_hog_active"));
                    } else {
                        a.notify_toast(t(loc, "settings.toast_shared_bus"));
                    }
                });
            }
        },
        cx,
    );

    // Per-DAC DoP confirmation: a DAC that does not decode DoP turns it into loud noise, so it is opt-in.
    let dop_sw = toggle_switch(
        "set-dop-confirm",
        target.dop_capable,
        p,
        |a, _| {
            let dev = a.audio.current_target().uid;
            let want = !a.audio.current_target().dop_capable;
            let loc = a.session.locale;
            if orbis_types::dop_consent::set_confirmed(&dev, want).is_err() {
                return;
            }
            // Re-selecting re-reads the confirmation, stops a running DoP stream and reloads at the same position.
            a.audio.select_target(&dev, a.exclusive_mode, a.resync_delay_ms, move |a, info, _| {
                if info.dop_capable {
                    a.toast_success(t(loc, "settings.toast_dop_on"));
                } else {
                    a.notify_toast(t(loc, if want { "settings.toast_dop_unsupported" } else { "settings.toast_dop_off" }));
                }
            });
        },
        cx,
    );

    let delay_ms = app.resync_delay_ms;
    let resync_ctrl = segment_group(
        vec![
            segment_btn("set-rs-0", "0ms", delay_ms == 0, p, |a, _| set_resync(a, 0), cx),
            segment_btn("set-rs-50", "50ms", delay_ms == 50, p, |a, _| set_resync(a, 50), cx),
            segment_btn("set-rs-150", "150ms", delay_ms == 150, p, |a, _| set_resync(a, 150), cx),
        ],
        p,
    );

    let upsample = dsp.upsample_mode;
    let upsample_ctrl = segment_group(
        vec![
            segment_btn("set-up-off", t(loc, "settings.upsample_off"), upsample == UpsampleMode::Off, p, |a, _| set_upsample(a, UpsampleMode::Off), cx),
            segment_btn(
                "set-up-pow2",
                t(loc, "settings.upsample_pow2"),
                upsample == UpsampleMode::MaxPcmPow2,
                p,
                |a, _| set_upsample(a, UpsampleMode::MaxPcmPow2),
                cx,
            ),
        ],
        p,
    );

    let sdm = dsp.dsd_modulator;
    let sdm_ctrl = segment_group(
        vec![
            segment_btn("set-sdm-off", t(loc, "settings.r128_off"), sdm == DsdModulatorMode::Off, p, |a, _| set_sdm(a, DsdModulatorMode::Off), cx),
            segment_btn("set-sdm-64", "DSD64", sdm == DsdModulatorMode::Dsd64DoP, p, |a, _| set_sdm(a, DsdModulatorMode::Dsd64DoP), cx),
            segment_btn("set-sdm-128", "DSD128", sdm == DsdModulatorMode::Dsd128DoP, p, |a, _| set_sdm(a, DsdModulatorMode::Dsd128DoP), cx),
        ],
        p,
    );

    let mut output_rows = vec![
        device_row,
        setting_row(t(loc, "settings.vol_mode"), t(loc, "settings.vol_mode_desc"), vol_ctrl, false, p),
        setting_row(t(loc, "settings.hog_mode"), t(loc, "settings.hog_mode_desc"), hog_sw, false, p),
        setting_row(t(loc, "settings.upsample"), t(loc, "settings.upsample_desc"), upsample_ctrl, false, p),
        setting_row(t(loc, "settings.sdm_mode"), t(loc, "settings.sdm_mode_desc"), sdm_ctrl, false, p),
        setting_row(t(loc, "settings.resync_delay"), t(loc, "settings.resync_delay_desc"), resync_ctrl, true, p),
    ];
    // The confirmation is stored on the machine that owns the DAC, so a remote client cannot set it.
    if !app.remote_bridge.is_remote_client() {
        output_rows.insert(3, setting_row(t(loc, "settings.dop_confirm"), t(loc, "settings.dop_confirm_desc"), dop_sw, false, p));
    }
    let output_card = section_card(t(loc, "settings.sec.output"), output_rows, p);
    (output_card, render_gear_card(app, p, cx))
}
