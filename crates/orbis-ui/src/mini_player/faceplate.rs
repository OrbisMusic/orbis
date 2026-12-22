use super::ROW_H;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::{OrbisApp, SettingsTab};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, Styled, div, linear_color_stop, linear_gradient,
    prelude::*, relative, rgb, rgba,
};
use orbis_types::{DspConfig, RepeatMode};

// Fixed metal faceplate (deliberately not themed).
const ENGRAVE: u32 = 0x232427;

/// One continuous brushed-metal sheen across the whole button strip: the light peaks over Play and
/// falls off to warm grey at both ends. Buttons are just engraved cells on top of it.
const STRIP_SHEEN: &[(f32, u32)] = &[
    (0.00, 0x7c746c),
    (0.14, 0x91887f),
    (0.30, 0xb7b3ae),
    (0.38, 0xcfcfcf),
    (0.47, 0xdadada),
    (0.53, 0xefefef),
    (0.59, 0xd2d2d2),
    (0.67, 0xc3c3c3),
    (0.76, 0xa6a6a6),
    (0.86, 0x8e8984),
    (1.00, 0x837b73),
];
/// Dim gunmetal rail under the effect row, lit just left of centre.
const RAIL_SHEEN: &[(f32, u32)] = &[(0.00, 0x17181a), (0.30, 0x222326), (0.50, 0x2e2f32), (0.62, 0x2b2c2f), (0.85, 0x1f2023), (1.00, 0x141517)];
/// Thin lit edge where the effect row meets the base.
const EDGE_SHEEN: &[(f32, u32)] = &[(0.00, 0x232427), (0.50, 0x3d3e42), (1.00, 0x1e1f22)];
/// Bright lip under the rail.
const LIP_SHEEN: &[(f32, u32)] = &[(0.00, 0x2a2b2e), (0.30, 0x3e3f43), (0.52, 0x5a5b60), (0.75, 0x404145), (1.00, 0x232427)];

/// Absolute horizontal-gradient slices that together make a multi-stop sheen (gpui gradients have two stops).
fn sheen(stops: &'static [(f32, u32)]) -> impl Iterator<Item = gpui::Div> {
    stops.windows(2).map(|w| {
        let ((x0, c0), (x1, c1)) = (w[0], w[1]);
        div().absolute().top_0().bottom_0().left(relative(x0)).w(relative(x1 - x0 + 0.002)).bg(linear_gradient(
            90.0,
            linear_color_stop(rgb(c0), 0.0),
            linear_color_stop(rgb(c1), 1.0),
        ))
    })
}

/// Vertical light falloff laid over a sheen: lit top edge, shaded bottom.
fn falloff(top: u32, bottom: u32) -> gpui::Div {
    div().absolute().top_0().bottom_0().left_0().right_0().bg(linear_gradient(180.0, linear_color_stop(rgba(top), 0.0), linear_color_stop(rgba(bottom), 1.0)))
}

pub(super) fn render_transport_row(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let s = &app.session;
    let repeat_icon = if s.repeat == RepeatMode::One { "mini-repeat-one" } else { "mini-repeat" };
    let muted = s.muted || s.volume == 0;
    let dimmed = app.mini_player.dim_restore.is_some();
    div()
        .relative()
        .w_full()
        .h(p.px(ROW_H))
        .flex_shrink_0()
        .flex()
        .border_t(p.bw())
        .border_b(p.bw())
        .border_color(rgb(0x141414))
        .children(sheen(STRIP_SHEEN))
        .child(falloff(0xffffff40, 0x00000038))
        .child(seg_btn("mini-shuffle", Glyph::Icon("mini-shuffle"), s.shuffle, 50.0, p, cx, |a| a.toggle_shuffle()).icon_tip(t(s.locale, "genres.shuffle"), p))
        .child(
            seg_btn("mini-repeat", Glyph::Icon(repeat_icon), s.repeat != RepeatMode::Off, 50.0, p, cx, |a| {
                a.session.repeat = a.session.repeat.next();
                a.mark_persist_dirty();
                a.notify_toast(crate::i18n::repeat_toast(a.session.locale, a.session.repeat));
            })
            .icon_tip(t(s.locale, "tip.repeat"), p),
        )
        .child(seg_btn("mini-prev", Glyph::Icon("mini-prev"), false, 58.0, p, cx, |a| a.move_track(-1, false)).icon_tip(t(s.locale, "tip.previous"), p))
        .child(
            seg_btn("mini-play", Glyph::Play(app.is_playing()), false, 58.0, p, cx, |a| a.toggle_play())
                .icon_tip(t(s.locale, if app.is_playing() { "hero.pause" } else { "track.play" }), p),
        )
        .child(seg_btn("mini-next", Glyph::Icon("mini-next"), false, 58.0, p, cx, |a| a.move_track(1, false)).icon_tip(t(s.locale, "tip.next"), p))
        .child(div().flex_1().h_full().border_l(p.bw()).border_color(rgba(0xffffff40)))
        .child(seg_btn("mini-dim", Glyph::Text("DIM"), dimmed, 50.0, p, cx, |a| a.toggle_mini_dim()))
        .child(seg_btn("mini-mute", Glyph::Text("MUTE"), muted, 50.0, p, cx, |a| a.toggle_mini_mute()))
        .into_any_element()
}

enum Glyph {
    Icon(&'static str),
    Play(bool),
    Text(&'static str),
}

/// 2:1 engraved glyph (assets/mini/*.svg, 36×18 viewBox).
fn wide_icon(name: &'static str, col: Rgba, p: Palette) -> AnyElement {
    gpui::svg().path(format!("icons/{name}.svg")).w(p.px(32.0)).h(p.px(16.0)).flex_shrink_0().text_color(col).into_any_element()
}

/// Engraved cell on the shared metal: dark groove on the right, lit edge on the left; latched = pressed in.
fn seg_btn(
    id: &'static str,
    glyph: Glyph,
    latched: bool,
    w: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
    on_press: fn(&mut OrbisApp),
) -> gpui::Stateful<gpui::Div> {
    let col = rgb(if latched { 0x0c0d0f } else { ENGRAVE });
    let content: AnyElement = match glyph {
        Glyph::Icon(ico) => wide_icon(ico, col, p),
        Glyph::Play(live) => wide_icon(if live { "mini-pause" } else { "mini-play" }, col, p),
        Glyph::Text(label) => div().text_size(p.text(14.0)).font_weight(FontWeight::EXTRA_BOLD).text_color(col).child(label).into_any_element(),
    };
    div()
        .id(id)
        .w(p.px(w))
        .h_full()
        .flex_shrink_0()
        .border_l(p.bw())
        .border_r(p.bw())
        .border_color(rgba(0x0000008c))
        .when(latched, |el| el.bg(linear_gradient(180.0, linear_color_stop(rgba(0x00000040), 0.0), linear_color_stop(rgba(0x00000014), 1.0))))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffffff1c)))
        .active(|s| s.bg(rgba(0x00000030)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(content)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            this.invalidate(Dirty::Track, cx);
        }))
}

/// Effect strip: real DSP switches (crossfeed, 24-bit dither) and the EQ preset.
pub(super) fn render_fx_row(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let dsp = &app.session.dsp;
    let on_ink = rgb(0xe8edf3);
    let off_ink = rgb(0x5a6068);
    // Crossfeed and Dither hug their labels; EQ takes the rest.
    let slot = |id: &'static str| {
        div()
            .id(id)
            .flex_none()
            .h_full()
            .px(p.px(10.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .overflow_hidden()
            .border_r(p.bw())
            .border_color(rgb(0x2a2f38))
            .text_size(p.text(13.0))
            .font_weight(FontWeight::BOLD)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    };
    let fx = |id: &'static str, label: String, on: bool, toggle: fn(&mut DspConfig), cx: &mut Context<'_, OrbisApp>| {
        let ink = if on { on_ink } else { off_ink };
        slot(id)
            .cursor_pointer()
            .text_color(ink)
            .child(icon_svg("power", 13.0 * p.m.zoom, ink))
            .child(div().whitespace_nowrap().child(label))
            .child(div().text_size(p.text(11.0)).child("▼"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut cfg = this.session.dsp.clone();
                toggle(&mut cfg);
                this.apply_dsp_silent(cfg);
                this.invalidate(Dirty::Fidelity, cx);
            }))
    };
    let eq_on = dsp.bands.iter().any(|b| b.gain_db.abs() > 0.01);
    let eq_label =
        if dsp.preset_name.is_empty() { "EQ".to_string() } else { format!("EQ: {}", crate::i18n::localize_dsp_preset(app.session.locale, &dsp.preset_name)) };
    div()
        .w_full()
        .h(p.px(26.0))
        .flex_shrink_0()
        .flex()
        .bg(linear_gradient(180.0, linear_color_stop(rgb(0x0e1117), 0.0), linear_color_stop(rgb(0x07090c), 1.0)))
        .child(fx(
            "mini-fx-crossfeed",
            crate::i18n::t(app.session.locale, "mini.crossfeed").into(),
            dsp.crossfeed_enabled,
            |c| c.crossfeed_enabled = !c.crossfeed_enabled,
            cx,
        ))
        .child(fx("mini-fx-dither", "Pro Dither".into(), dsp.dither_24bit, |c| c.dither_24bit = !c.dither_24bit, cx))
        .child(
            slot("mini-fx-eq")
                .flex_1()
                .min_w(p.px(0.0))
                .border_r_0()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_settings_tab(SettingsTab::Audio);
                    this.invalidate(Dirty::Nav, cx);
                }))
                .text_color(if eq_on { on_ink } else { off_ink })
                .child(icon_svg("power", 13.0 * p.m.zoom, if eq_on { on_ink } else { off_ink }))
                .child(div().flex_1().min_w(p.px(0.0)).truncate().child(eq_label))
                .child(div().text_size(p.text(11.0)).child("▼")),
        )
        .into_any_element()
}

/// Bottom of the case, top to bottom: lit top edge, black seam, gunmetal rail, bright lip, dark seam, black foot.
/// Every metal layer peaks a little right of centre, like the strip above it.
pub(super) fn render_base_strip(p: Palette) -> AnyElement {
    let band = |h: f32, stops: &'static [(f32, u32)], top: u32, bottom: u32| {
        div().relative().w_full().h(p.px(h)).flex_shrink_0().children(sheen(stops)).child(falloff(top, bottom))
    };
    div()
        .w_full()
        .flex_1()
        .flex()
        .flex_col()
        .child(band(1.0, EDGE_SHEEN, 0x00000000, 0x00000000))
        .child(div().w_full().h(p.px(1.5)).flex_shrink_0().bg(rgb(0x020202)))
        .child(band(8.0, RAIL_SHEEN, 0x00000040, 0xffffff0a))
        .child(band(1.0, LIP_SHEEN, 0x00000000, 0x00000000))
        .child(div().w_full().h(p.px(1.5)).flex_shrink_0().bg(rgb(0x0b0b0c)))
        .child(div().w_full().flex_1().bg(linear_gradient(180.0, linear_color_stop(rgb(0x0e0e0f), 0.0), linear_color_stop(rgb(0x000000), 1.0))))
        .into_any_element()
}
