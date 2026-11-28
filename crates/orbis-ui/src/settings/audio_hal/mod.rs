use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context};
use orbis_types::VolumeMode;

mod device;
mod gear;

pub(super) fn render_output_and_gear_cards(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (AnyElement, AnyElement) {
    let loc = app.session.locale;
    let device_row = device::render_device_row(app, p, cx);

    let vol_mode = app.session.volume_mode;
    let vol_ctrl = segment_group(
        vec![
            segment_btn(
                "set-vm-dsp",
                t(loc, "settings.vol_dsp"),
                vol_mode == VolumeMode::Dsp64Bit,
                p,
                |a, _| set_vol_mode(a, VolumeMode::Dsp64Bit),
                cx,
            ),
            segment_btn(
                "set-vm-hw",
                t(loc, "settings.vol_hw"),
                vol_mode == VolumeMode::DeviceHardware,
                p,
                |a, _| set_vol_mode(a, VolumeMode::DeviceHardware),
                cx,
            ),
            segment_btn(
                "set-vm-fix",
                t(loc, "settings.vol_fixed"),
                vol_mode == VolumeMode::Fixed,
                p,
                |a, _| set_vol_mode(a, VolumeMode::Fixed),
                cx,
            ),
        ],
        p,
    );

    let hog_sw = toggle_switch(
        "set-hog-mode",
        app.exclusive_mode,
        p,
        |a, _| {
            let want = !a.exclusive_mode;
            let name = a.audio.device_name.clone();
            let delay = a.resync_delay_ms;
            let loc = a.session.locale;
            if a.remote_bridge.is_remote_client() {
                a.exclusive_mode = want;
                a.remote_bridge
                    .send_async(orbis_types::OrbisCommand::SelectTarget {
                        name,
                        exclusive: want,
                        resync_delay_ms: delay,
                    });
                a.notify_toast(t(
                    loc,
                    if want {
                        "settings.toast_remote_exclusive"
                    } else {
                        "settings.toast_remote_shared"
                    },
                ));
            } else {
                let info = a.audio.select_target(&name, want, delay);
                a.exclusive_mode = info.exclusive_hog;
                if want && !info.exclusive_hog {
                    a.notify_toast(t(loc, "settings.toast_hog_denied"));
                } else if info.exclusive_hog {
                    a.toast_success(t(loc, "settings.toast_hog_active"));
                } else {
                    a.notify_toast(t(loc, "settings.toast_shared_bus"));
                }
            }
        },
        cx,
    );

    let delay_ms = app.resync_delay_ms;
    let resync_ctrl = segment_group(
        vec![
            segment_btn(
                "set-rs-0",
                "0ms",
                delay_ms == 0,
                p,
                |a, _| set_resync(a, 0),
                cx,
            ),
            segment_btn(
                "set-rs-50",
                "50ms",
                delay_ms == 50,
                p,
                |a, _| set_resync(a, 50),
                cx,
            ),
            segment_btn(
                "set-rs-150",
                "150ms",
                delay_ms == 150,
                p,
                |a, _| set_resync(a, 150),
                cx,
            ),
        ],
        p,
    );

    let output_card = section_card(
        t(loc, "settings.sec.output"),
        vec![
            device_row,
            setting_row(
                t(loc, "settings.vol_mode"),
                t(loc, "settings.vol_mode_desc"),
                vol_ctrl,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.hog_mode"),
                t(loc, "settings.hog_mode_desc"),
                hog_sw,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.resync_delay"),
                t(loc, "settings.resync_delay_desc"),
                resync_ctrl,
                true,
                p,
            ),
        ],
        p,
    );

    let gear_card = gear::render_gear_card(app, p, cx);
    (output_card, gear_card)
}

fn set_vol_mode(app: &mut OrbisApp, mode: VolumeMode) {
    app.session.volume_mode = mode;
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge
            .send_async(orbis_types::OrbisCommand::SetVolumeMode { mode });
    } else {
        app.sync_audio_dsp();
    }
    app.persist();
}

fn set_resync(app: &mut OrbisApp, ms: u16) {
    app.resync_delay_ms = ms;
    let name = app.audio.device_name.clone();
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge
            .send_async(orbis_types::OrbisCommand::SelectTarget {
                name,
                exclusive: app.exclusive_mode,
                resync_delay_ms: ms,
            });
    } else {
        let _ = app.audio.select_target(&name, app.exclusive_mode, ms);
    }
}
