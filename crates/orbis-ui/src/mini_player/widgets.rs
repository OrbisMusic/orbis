use super::TITLE_H;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, StatefulInteractiveElement,
    Styled, Transformation, WindowControlArea, canvas, div, fill, img, linear_color_stop, linear_gradient, point, prelude::*, px, radians, rgb, rgba, size,
};

const TITLE_INK: u32 = 0x3d3f43;

/// Brushed-silver title bar with the engraved ORBIS wordmark (fixed metal, not themed).
pub fn render_mini_titlebar(app: &OrbisApp, hud_label: Option<String>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let sticky = app.mini_player.sticky;
    let ink = rgb(TITLE_INK);

    div()
        .id("mini-titlebar")
        .group("mini-titlebar")
        .relative()
        .w_full()
        .h(p.px(TITLE_H))
        .pl(p.px(10.0))
        .pr(p.px(10.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(6.0))
        .bg(linear_gradient(180.0, linear_color_stop(rgb(0xe4e4e4), 0.0), linear_color_stop(rgb(0x9d9d9d), 1.0)))
        .border_b(p.bw())
        .border_color(rgb(0x1c1c1c))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.toggle_mini_player(cx);
                    cx.stop_propagation();
                    this.invalidate(Dirty::All, cx);
                }
            }),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(p.text(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0x4a4c50))
                .child("O R B I S"),
        )
        .child(
            div().flex_1().min_w(p.px(0.0)).flex().items_center().when_some(hud_label, |el, text| {
                el.child(div().text_size(p.text(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(ink).truncate().child(text))
            }),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(p.px(4.0))
                .opacity(0.0)
                .group_hover("mini-titlebar", |s| s.opacity(1.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("mini-sticky-btn")
                        .icon_tip(t(app.session.locale, if sticky { "mini.pinned" } else { "mini.pin" }), p)
                        .size(p.px(18.0))
                        .rounded(p.r(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0x0000001a)))
                        .child(icon_svg(if sticky { "pin-fill" } else { "pin" }, 11.0 * p.m.zoom, ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_sticky();
                            this.invalidate(Dirty::Layer(LayerKind::MiniPlayer), cx);
                        })),
                )
                .child(
                    div()
                        .id("mini-expand-btn")
                        .icon_tip(t(app.session.locale, "mini.return_full"), p)
                        .size(p.px(18.0))
                        .rounded(p.r(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0x0000001a)))
                        .child(icon_svg("maximize-2", 11.0 * p.m.zoom, ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_player(cx);
                            this.invalidate(Dirty::All, cx);
                        })),
                ),
        )
        .child(
            div()
                .id("mini-settings-btn")
                .icon_tip(t(app.session.locale, "shortcut.settings"), p)
                .size(p.px(18.0))
                .flex_shrink_0()
                .rounded(p.r(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x0000001a)))
                .child(icon_svg("settings", 12.0 * p.m.zoom, ink))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| this.run_shortcut("nav.settings", cx))),
        )
        .into_any_element()
}

/// Bare waveform: played part in full ink, the rest faded. Click/drag scrubs.
pub fn render_lcd_wave(wave: Vec<u8>, progress: f32, ink: Rgba, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let entity = cx.entity().downgrade();
    div()
        .id("mini-lcd-wave")
        .w_full()
        .h(p.px(32.0))
        .flex_shrink_0()
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.wave_dragging = true;
                this.scrub_waveform_at(ev.position.x);
                this.invalidate(Dirty::ClockSecond, cx);
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = entity.update(cx, |app, _| app.wave_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    if !w.is_finite() || w <= 8.0 {
                        return;
                    }
                    let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                    let mid = y0 + h * 0.5;
                    let norm = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
                    let head_x = x0 + w * norm;
                    let lit = ink;
                    let idle = Rgba { a: 0.28, ..ink };
                    let cols = (w / 1.5) as usize;
                    let max_v = f32::from(*wave.iter().max().unwrap_or(&1).max(&1));
                    for i in 0..cols {
                        let x = x0 + i as f32 * 1.5;
                        let v = if wave.is_empty() { 0.06 } else { f32::from(wave[i * wave.len() / cols]) / max_v };
                        let bh = (v * (h - 6.0)).max(1.0);
                        window.paint_quad(fill(
                            Bounds { origin: point(px(x), px(mid - bh * 0.5)), size: size(px(1.0), px(bh)) },
                            if x < head_x { lit } else { idle },
                        ));
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Chrome volume knob straddling the display and button row, drawn from SVG (assets/mini/knob-*.svg).
/// The body and its reflection stay put like real studio lighting; pointer, tip and knurled rim rotate with the value.
pub fn render_volume_knob(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let turn = (-135.0 + 270.0 * app.mini_player.knob_vis / 100.0).to_radians(); // spring-smoothed position
    let grabbed = app.mini_player.knob_drag.is_some();
    let entity = cx.entity().downgrade();
    let readout_alpha = app.mini_player.knob_label_alpha(std::time::Instant::now());
    // Rolls with the spring-smoothed knob, so the digits count up/down as it turns.
    let readout = if app.session.muted { "MUTE".to_string() } else { format!("{}", app.mini_player.knob_vis.round().clamp(0.0, 100.0) as u8) };
    let side = 120.0 * p.m.zoom;
    let layer =
        |name: &'static str, col: Rgba| div().absolute().inset_0().child(icon_svg(name, side, col).with_transformation(Transformation::rotate(radians(turn))));
    div()
        .id("mini-volume-knob")
        .absolute()
        .top(p.px(4.0))
        .right(p.px(97.0))
        .size(p.px(120.0))
        .rounded(p.r(999.0))
        .cursor(if grabbed { gpui::CursorStyle::ClosedHand } else { gpui::CursorStyle::OpenHand })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.begin_mini_knob(f32::from(ev.position.x), f32::from(ev.position.y));
                this.invalidate(Dirty::Volume, cx);
            }),
        )
        .child(img("mini/knob-body.svg").absolute().inset_0().size_full())
        .child(layer("mini-knob-knurl", rgba(0xffffff2e)))
        .child(layer("mini-knob-pointer", rgb(0xe9eef4)))
        .child(layer("mini-knob-tip", rgb(0x8fc4ee)))
        .when(readout_alpha > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(p.text(13.0))
                    .font_weight(FontWeight::BOLD)
                    // Fixed dim grey, part of the metal knob rather than the themed LCD.
                    .text_color(Rgba { r: 0.72, g: 0.73, b: 0.75, a: 0.5 * readout_alpha })
                    .child(readout),
            )
        })
        .child(
            canvas(
                move |bounds, _, cx| {
                    let c = bounds.center();
                    let _ = entity.update(cx, |app, _| app.mini_player.knob_center = Some((f32::from(c.x), f32::from(c.y))));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .into_any_element()
}
