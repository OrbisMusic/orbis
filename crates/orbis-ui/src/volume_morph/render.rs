use super::{BTN, EXTRA_W};
use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba,
    StatefulInteractiveElement, Styled, canvas, div, fill, point, prelude::*, px, size,
};
use std::time::Instant;

pub fn render_volume_morph(app: &OrbisApp, eff_vol: u8, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let m = &app.vol_ui;
    let o = m.open.x.max(0.0);
    let oc = o.min(1.0);
    let flash = m.flash();
    let active = if m.dragging { 1.0 } else { 0.0 };
    let disp = m.vol.x.clamp(0.0, 1.0);
    let icon = if eff_vol == 0 {
        "volume-x"
    } else if eff_vol < 50 {
        "volume-1"
    } else {
        "volume-2"
    };
    let glow = (0.35 * flash + 0.22 * active).max(0.0);
    let entity = cx.entity().downgrade();
    // Pressed (clicking or dragging): brightest fill and a solid accent border.
    let (pressed_bg, pressed_border) = (Rgba { a: 0.26, ..p.accent }, p.accent);

    div()
        .id("vol-morph")
        .relative()
        .h(p.px(BTN))
        .w(p.px(BTN + EXTRA_W * o))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .overflow_hidden()
        .flex()
        .items_center()
        .map(|el| {
            if m.dragging {
                el.bg(pressed_bg).border(p.bw()).border_color(pressed_border)
            } else {
                el.bg(Rgba { a: p.active_glass.a * oc, ..p.active_glass })
                    .border(p.bw())
                    .border_color(Rgba { a: (0.35 * oc + 0.6 * flash).min(1.0), ..p.accent })
            }
        })
        .active(move |s| s.bg(pressed_bg).border_color(pressed_border))
        .when(glow > 0.01, |el| {
            el.shadow(vec![BoxShadow {
                color: Rgba { a: glow, ..p.accent }.into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(14.0),
                spread_radius: px(1.0),
            }])
        })
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.vol_ui.hovered = *hovered;
            this.vol_ui.left_at = (!*hovered).then(Instant::now);
            this.invalidate(Dirty::player_right(), cx);
        }))
        .child(
            div()
                .id("titlebar-mute")
                .icon_tip(crate::i18n::t(app.session.locale, if eff_vol == 0 { "tip.unmute" } else { "tip.mute" }), p)
                .size(p.px(BTN - 2.0))
                .flex_shrink_0()
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(icon, 15.0 * p.m.zoom, if oc > 0.5 { p.accent } else { p.subtle }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_mute();
                    this.invalidate(Dirty::Volume, cx);
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .h_full()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .pl(p.px(2.0))
                .pr(p.px(10.0))
                .opacity(((oc - 0.25) / 0.75).clamp(0.0, 1.0))
                .child(
                    div()
                        .id("vol-hitbox")
                        .flex_1()
                        .min_w(p.px(0.0))
                        .h(p.px(22.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                this.vol_ui.dragging = true;
                                this.set_volume_at_x(ev.position.x);
                                cx.stop_propagation();
                                this.invalidate(Dirty::Volume, cx);
                            }),
                        )
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    let _ = entity.update(cx, |app, _| app.vol_bounds = Some(bounds));
                                },
                                move |bounds: Bounds<Pixels>, _, window, _| {
                                    let w = f32::from(bounds.size.width);
                                    let x = f32::from(bounds.origin.x);
                                    let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                                    let th = 3.0 + 1.5 * active;
                                    let fw = w * disp;
                                    let bar = |x0: f32, bw: f32, c: Rgba| {
                                        fill(Bounds { origin: point(px(x0), px(cy - th / 2.0)), size: size(px(bw), px(th)) }, c).corner_radii(p.px(th / 2.0))
                                    };
                                    window.paint_quad(bar(x, w, p.vol_track));
                                    window.paint_quad(bar(x, fw, p.accent));
                                    let dot = |r: f32, c: Rgba| {
                                        fill(Bounds { origin: point(px(x + fw - r), px(cy - r)), size: size(px(r * 2.0), px(r * 2.0)) }, c)
                                            .corner_radii(p.px(r))
                                    };
                                    let halo = 0.18 + 0.3 * active.max(flash);
                                    window.paint_quad(dot((7.0 + 4.0 * active) * oc, Rgba { a: halo, ..p.accent }));
                                    window.paint_quad(dot((4.5 + 1.0 * active) * oc, p.accent));
                                },
                            )
                            .size_full(),
                        ),
                )
                .child(
                    div()
                        .w(p.px(24.0))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .text_size(p.text(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if flash > 0.05 || m.dragging { p.accent } else { p.subtle })
                        .child(format!("{}", (disp * 100.0).round() as u8)),
                ),
        )
        .into_any_element()
}
