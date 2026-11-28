use super::super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::i18n::{repeat_toast, t};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context};
use orbis_types::RepeatMode;

pub(super) fn render_playback_card(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let shuf_sw = toggle_switch(
        "set-shuffle",
        app.session.shuffle,
        p,
        |a, _| a.toggle_shuffle(),
        cx,
    );
    let rep = app.session.repeat;
    let rep_ctrl = segment_group(
        vec![
            segment_btn(
                "set-rep-off",
                t(loc, "settings.repeat_off"),
                rep == RepeatMode::Off,
                p,
                |a, _| set_repeat(a, RepeatMode::Off),
                cx,
            ),
            segment_btn(
                "set-rep-all",
                t(loc, "settings.repeat_queue"),
                rep == RepeatMode::Queue,
                p,
                |a, _| set_repeat(a, RepeatMode::Queue),
                cx,
            ),
            segment_btn(
                "set-rep-one",
                t(loc, "settings.repeat_one"),
                rep == RepeatMode::One,
                p,
                |a, _| set_repeat(a, RepeatMode::One),
                cx,
            ),
        ],
        p,
    );

    let playback_card = section_card(
        t(loc, "settings.sec.playback"),
        vec![
            setting_row(
                t(loc, "settings.shuffle"),
                t(loc, "settings.shuffle_desc"),
                shuf_sw,
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.repeat"),
                t(loc, "settings.repeat_desc"),
                rep_ctrl,
                true,
                p,
            ),
        ],
        p,
    );
    playback_card
}

fn set_repeat(app: &mut OrbisApp, mode: RepeatMode) {
    app.session.repeat = mode;
    app.persist();
    app.notify_toast(repeat_toast(app.session.locale, mode));
}
