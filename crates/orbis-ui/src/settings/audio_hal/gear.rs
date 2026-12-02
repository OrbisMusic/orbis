use super::super::{section_card, segment_btn, segment_group, setting_row};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context};
use orbis_control::GearProfileStore;
use orbis_types::{DsdModulatorMode, UpsampleMode, VolumeMode};

pub(super) fn render_gear_card(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let gear_store = GearProfileStore::new();
    let gear_btns = gear_store
        .list()
        .iter()
        .map(|gp| {
            let pid = gp.id.clone();
            let name = gp.name.clone();
            let cfg = gp.dsp.clone();
            let delay = gp.resync_delay_ms;
            let active = dsp.preset_name == cfg.preset_name;
            let pid_click = pid.clone();
            segment_btn(
                format!("set-gear-{pid}"),
                gp.dsp.preset_name.clone(),
                active,
                p,
                move |a, _| {
                    a.resync_delay_ms = delay;
                    if a.remote_bridge.is_remote_client() {
                        a.remote_bridge.send_async(orbis_types::OrbisCommand::ApplyGearProfile { profile_id: pid_click.clone() });
                    } else {
                        let dev = a.audio.current_target().uid;
                        a.audio.select_target(&dev, a.exclusive_mode, delay, |_, _, _| {});
                        let merged = if cfg.is_identity() { cfg.clone() } else { a.session.dsp.with_eq_preset(cfg.clone()) };
                        a.apply_dsp(merged);
                    }
                    a.notify_toast(tf(a.session.locale, "settings.toast_gear_profile", &[("name", &name)]));
                },
                cx,
            )
        })
        .collect();
    section_card(
        t(loc, "settings.sec.gear"),
        vec![setting_row(t(loc, "settings.gear_presets"), t(loc, "settings.gear_presets_desc"), segment_group(gear_btns, p), true, p)],
        p,
    )
}

pub(super) fn set_vol_mode(app: &mut OrbisApp, mode: VolumeMode) {
    app.session.volume_mode = mode;
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge.send_async(orbis_types::OrbisCommand::SetVolumeMode { mode });
    } else {
        app.audio.set_volume_mode(mode);
    }
    app.persist();
}

pub(super) fn set_upsample(app: &mut OrbisApp, mode: UpsampleMode) {
    let mut cfg = app.session.dsp.clone();
    cfg.upsample_mode = mode;
    app.apply_dsp_silent(cfg);
}

pub(super) fn set_sdm(app: &mut OrbisApp, mode: DsdModulatorMode) {
    let mut cfg = app.session.dsp.clone();
    cfg.dsd_modulator = mode;
    app.apply_dsp_silent(cfg);
}

pub(super) fn set_resync(app: &mut OrbisApp, ms: u16) {
    app.resync_delay_ms = ms;
    let uid = app.audio.current_target().uid;
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge.send_async(orbis_types::OrbisCommand::SelectTarget { uid, exclusive: app.exclusive_mode, resync_delay_ms: ms });
    } else {
        app.audio.select_target(&uid, app.exclusive_mode, ms, |_, _, _| {});
    }
}
