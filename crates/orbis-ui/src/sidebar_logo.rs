use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, BoxShadow, IntoElement, ParentElement, Rgba, Styled, Transformation, div, point, px, radians};

/// Brand mark; while playing (and `logo_pulse` on) it orbits, glows with the RMS level and emits a ripple ring.
pub(crate) fn render_logo(app: &OrbisApp, p: Palette) -> AnyElement {
    const SIZE: f32 = 34.0;
    if !(app.session.slots.logo_pulse && app.is_playing()) {
        return icon_svg("orbit", SIZE, p.accent).into_any_element();
    }
    let secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let m = app.audio.meter_snapshot();
    let level = ((m.rms_db[0].max(m.rms_db[1]) + 48.0) / 48.0).clamp(0.0, 1.0);
    let ripple = (secs / 2.4).fract();
    let ring = SIZE * (0.8 + ripple * 0.7);
    let centered = || div().absolute().inset_0().flex().items_center().justify_center();
    div()
        .relative().size(p.px(SIZE)).flex_shrink_0()
        .child(centered().child(
            div().size(p.px(SIZE * 0.6)).rounded_full().shadow(vec![BoxShadow {
                color: Rgba { a: 0.25 + 0.5 * level, ..p.accent }.into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(10.0 + 22.0 * level),
                spread_radius: px(2.0 + 6.0 * level),
            }]),
        ))
        .child(centered().child(
            div().size(p.px(ring)).flex_shrink_0().rounded_full().border(p.bw()).border_color(Rgba { a: 0.55 * (1.0 - ripple), ..p.accent }),
        ))
        .child(centered().child(
            icon_svg("orbit", SIZE * (1.0 + 0.06 * level), p.accent)
                .with_transformation(Transformation::rotate(radians(secs * std::f32::consts::TAU / 9.0))),
        ))
        .into_any_element()
}
