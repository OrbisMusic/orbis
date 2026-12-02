use super::super::{segment_btn, segment_group, toggle_switch};
use super::edit_headspace;
use super::params::{HsParam, TRACKS};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Styled, canvas, div, prelude::*,
};
use orbis_types::{DitherBits, HeadSpaceConfig, LocaleId, NoiseShaping};

pub(super) fn slider(param: HsParam, cfg: &HeadSpaceConfig, loc: LocaleId, active: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let v = param.get(cfg);
    let u = param.to_unit(v);
    let origin: f32 = if param.is_bipolar() { 0.5 } else { 0.0 };
    let (lo, hi) = (origin.min(u), origin.max(u));
    let group: SharedString = format!("hs-sl-{}", param.idx()).into();
    let accent = if active { p.accent } else { p.subtle };
    let track = div()
        .id(("hs-track", param.idx()))
        .group(group.clone())
        .relative()
        .flex_1()
        .min_w(p.px(120.0))
        .h(p.px(24.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    let d = param.get(&HeadSpaceConfig::default());
                    edit_headspace(this, true, |c| param.set(c, d));
                } else {
                    this.engine_ui.hs_drag = Some((param, false));
                    this.drag_headspace_at(ev.position);
                }
                this.invalidate_each([Dirty::Fidelity, Dirty::Toast], cx);
            }),
        )
        .child(canvas(move |b, _, _| TRACKS.with(|t| t.borrow_mut()[param.idx()] = Some(b)), |_, _, _, _| {}).absolute().size_full())
        // Rail, fill, centre tick, thumb.
        .child(div().absolute().left_0().right_0().top(p.px(10.0)).h(p.px(4.0)).rounded(p.r(999.0)).bg(p.vol_track))
        .child(div().absolute().top(p.px(10.0)).h(p.px(4.0)).rounded(p.r(999.0)).bg(accent).left(gpui::relative(lo)).w(gpui::relative(hi - lo)))
        .when(param.is_bipolar(), |el| el.child(div().absolute().top(p.px(7.0)).h(p.px(10.0)).w(p.px(1.0)).left(gpui::relative(0.5)).bg(p.muted)))
        .child(
            div()
                .absolute()
                .top(p.px(5.0))
                .left(gpui::relative(u))
                .ml(p.px(-7.0))
                .size(p.px(14.0))
                .rounded(p.r(999.0))
                .bg(p.ink)
                .border(p.px(2.0))
                .border_color(accent)
                .group_hover(group, |s| s.border_color(p.ink).bg(accent)),
        );
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .py(p.px(3.0))
        .child(div().w(p.px(132.0)).flex_shrink_0().text_size(p.text(12.6)).text_color(p.ink).child(param.label(loc)))
        .child(track)
        .child(
            div()
                .w(p.px(72.0))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(p.text(12.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { p.ink } else { p.subtle })
                .child(param.format(v)),
        )
        .into_any_element()
}

pub(super) fn group_title(title: &str, p: Palette) -> AnyElement {
    div().pt(p.px(6.0)).text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title.to_uppercase()).into_any_element()
}

/// Pro Dither: (description, control). The description explains a high-rate shaping fallback.
pub(in crate::settings) fn render_dither_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let d = dsp.dither;
    let set = |f: fn(&mut orbis_types::DitherConfig)| {
        move |a: &mut OrbisApp, _: &mut Context<'_, OrbisApp>| {
            let mut cfg = a.session.dsp.clone();
            f(&mut cfg.dither);
            cfg.dither_24bit = true;
            a.apply_dsp_silent(cfg);
        }
    };
    let on = dsp.dither_24bit;
    let bits = segment_group(
        vec![
            segment_btn("dz-16", "16", on && d.bits == DitherBits::Bits16, p, set(|c| c.bits = DitherBits::Bits16), cx),
            segment_btn("dz-20", "20", on && d.bits == DitherBits::Bits20, p, set(|c| c.bits = DitherBits::Bits20), cx),
            segment_btn("dz-24", "24", on && d.bits == DitherBits::Bits24, p, set(|c| c.bits = DitherBits::Bits24), cx),
        ],
        p,
    );
    let shaping = segment_group(
        vec![
            segment_btn("dz-flat", t(loc, "dither.flat"), on && d.shaping == NoiseShaping::Off, p, set(|c| c.shaping = NoiseShaping::Off), cx),
            segment_btn("dz-light", t(loc, "dither.light"), on && d.shaping == NoiseShaping::Light, p, set(|c| c.shaping = NoiseShaping::Light), cx),
            segment_btn(
                "dz-psy",
                t(loc, "dither.psycho"),
                on && d.shaping == NoiseShaping::Psychoacoustic,
                p,
                set(|c| c.shaping = NoiseShaping::Psychoacoustic),
                cx,
            ),
        ],
        p,
    );
    let toggle = toggle_switch(
        "set-dither",
        on,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.dither_24bit = !cfg.dither_24bit;
            a.apply_dsp_silent(cfg);
        },
        cx,
    );
    let fallback = on && d.shaping == NoiseShaping::Psychoacoustic && app.audio.device_rate > 50_000;
    let desc =
        if fallback { format!("{} · {}", t(loc, "settings.dither_desc"), t(loc, "dither.fallback")) } else { t(loc, "settings.dither_desc").to_string() };
    let ctrl = div().flex().items_center().gap(p.px(8.0)).child(bits).child(shaping).child(toggle).into_any_element();
    (desc, ctrl)
}
