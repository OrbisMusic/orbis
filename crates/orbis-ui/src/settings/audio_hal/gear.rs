use super::super::{section_card, segment_btn, segment_group, setting_row};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context};
use orbis_control::GearProfileStore;

pub(super) fn render_gear_card(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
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
                        a.remote_bridge
                            .send_async(orbis_types::OrbisCommand::ApplyGearProfile {
                                profile_id: pid_click.clone(),
                            });
                    } else {
                        let dev = a.audio.device_name.clone();
                        let _ = a.audio.select_target(&dev, a.exclusive_mode, delay);
                        a.apply_dsp(cfg.clone());
                    }
                    a.notify_toast(tf(
                        a.session.locale,
                        "settings.toast_gear_profile",
                        &[("name", &name)],
                    ));
                },
                cx,
            )
        })
        .collect();
    let gear_card = section_card(
        t(loc, "settings.sec.gear"),
        vec![setting_row(
            t(loc, "settings.gear_presets"),
            t(loc, "settings.gear_presets_desc"),
            segment_group(gear_btns, p),
            true,
            p,
        )],
        p,
    );
    gear_card
}
