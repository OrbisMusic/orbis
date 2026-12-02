mod card;
mod keys;
mod library;
mod mode;
mod secs;

use crate::i18n::t;
use crate::settings::{section_card, setting_row};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder};

/// Settings ▸ Visualizer: playback, keyboard and the preset library.
pub fn render_settings_tab(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let spin = app.engine_ui.anim_epoch.elapsed().as_secs_f32();

    let secs_ctrl = secs::secs_ctrl(app, p, cx);
    let library = library::library(app, p, cx, spin);
    let key_rows = keys::key_rows(app, p, cx);
    let mode_ctrl = mode::mode_ctrl(app, p, cx);

    let enabled = app.session.visualizer_enabled;
    let enable_sw = crate::settings::toggle_switch(
        "set-viz-enabled",
        enabled,
        p,
        |a, _| {
            a.session.visualizer_enabled = !a.session.visualizer_enabled;
            a.persist();
        },
        cx,
    );
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(section_card(t(loc, "viz.sec_feature"), vec![setting_row(t(loc, "viz.enable"), t(loc, "viz.enable_desc"), enable_sw, true, p)], p))
        // Off: only the switch; the rest would configure something that never runs.
        .when(enabled, |el| {
            el.child(section_card(
                t(loc, "viz.sec_play"),
                vec![
                    setting_row(t(loc, "viz.duration"), t(loc, "viz.duration_desc"), secs_ctrl, false, p),
                    setting_row(t(loc, "viz.rotation"), t(loc, "viz.rotation_desc"), mode_ctrl, true, p),
                ],
                p,
            ))
            .child(section_card(t(loc, "viz.sec_keys"), key_rows, p))
            .child(section_card(t(loc, "viz.library"), vec![library], p))
        })
        .into_any_element()
}
