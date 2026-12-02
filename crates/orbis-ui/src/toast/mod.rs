mod center;
mod clamped_text;
mod queue;

pub use center::{render_notif_bell, render_notif_panel};
pub use queue::{ToastItem, ToastKind, ToastQueue};

use clamped_text::{ClampedToastText, normalize_toast_text};

use crate::assets::{icon_svg, render_spinner};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, BoxShadow, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point,
    prelude::*, px, rgb, rgba,
};
use queue::{ENTER_SECS, EXIT_SECS, ICON_DELAY_SECS, ICON_POP_SECS, STACK_AFTER};
use std::time::Instant;

fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let (ax, bx, cx) = (3.0 * x1 - 3.0 * x2 + 1.0, 3.0 * x2 - 6.0 * x1, 3.0 * x1);
    let (ay, by, cy) = (3.0 * y1 - 3.0 * y2 + 1.0, 3.0 * y2 - 6.0 * y1, 3.0 * y1);
    let mut u = t;
    for _ in 0..6 {
        let x = ((ax * u + bx) * u + cx) * u - t;
        let dx = (3.0 * ax * u + 2.0 * bx) * u + cx;
        if dx.abs() < 1e-6 {
            break;
        }
        u = (u - x / dx).clamp(0.0, 1.0);
    }
    ((ay * u + by) * u + cy) * u
}

fn render_toast_icon(kind: ToastKind, icon_secs: f32, is_light: bool, p: Palette) -> Option<AnyElement> {
    match kind {
        ToastKind::Blank => None,
        ToastKind::Update => Some(
            div()
                .size(p.px(22.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("download", 12.5 * p.m.zoom, p.accent))
                .into_any_element(),
        ),
        ToastKind::Loading => {
            let track = if is_light { rgb(0xe0e0e0) } else { rgba(0xffffff38) };
            let head = if is_light { rgb(0x616161) } else { p.ink };
            Some(
                div()
                    .size(p.px(20.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(render_spinner(14.0, icon_secs, track, head))
                    .into_any_element(),
            )
        }
        ToastKind::Success | ToastKind::Error => {
            let raw = ((icon_secs - ICON_DELAY_SECS) / ICON_POP_SECS).clamp(0.0, 1.0);
            let scale = cubic_bezier(0.175, 0.885, 0.32, 1.275, raw);
            let glyph_alpha = ((icon_secs - ICON_DELAY_SECS - 0.08) / 0.16).clamp(0.0, 1.0);
            let (bg, ico, ico_sz) = if kind == ToastKind::Success { (rgb(0x61d345), "check", 12.0) } else { (rgb(0xff4b4b), "x", 11.5) };
            Some(
                div()
                    .size(p.px(20.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(raw > 0.001, |el| {
                        el.child(
                            div()
                                .size(p.px(20.0 * scale))
                                .rounded(p.r(999.0))
                                .bg(bg)
                                .opacity(raw.sqrt())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().opacity(glyph_alpha).child(icon_svg(ico, ico_sz * scale.clamp(0.0, 1.1), rgb(0xffffff)))),
                        )
                    })
                    .into_any_element(),
            )
        }
    }
}

pub fn render_toaster(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    let is_light = app.session.color_mode.is_light();
    let ink = if is_light { rgb(0x363636) } else { p.ink };
    let border = if is_light { rgba(0x0000000f) } else { rgba(0xffffff1a) };
    let (sh_a, sh_b) = if is_light { (0.10_f32, 0.05_f32) } else { (0.34_f32, 0.18_f32) };

    let live = app.toasts.live_count();
    let stacked = live > STACK_AFTER && !app.toasts.expanded;
    // Collapsed: cards up to and including the newest live one, so exiting cards above it still fade out.
    let shown: Vec<_> = if stacked {
        let front = app.toasts.items.iter().position(|t| t.dismissed_at.is_none()).unwrap_or(0);
        app.toasts.items.iter().take(front + 1).collect()
    } else {
        app.toasts.items.iter().collect()
    };
    let cards = shown.into_iter().map(|t| {
        let id = t.id;
        let (mt, mb, opacity) = if let Some(dis) = t.dismissed_at {
            let rx = (now.saturating_duration_since(dis).as_secs_f32() / EXIT_SECS).clamp(0.0, 1.0);
            let x = cubic_bezier(0.06, 0.71, 0.55, 1.0, rx);
            (-16.0 * x, 8.0 - 30.0 * x, (1.0 - x).clamp(0.0, 1.0))
        } else {
            let re = (now.saturating_duration_since(t.created_at).as_secs_f32() / ENTER_SECS).clamp(0.0, 1.0);
            let e = cubic_bezier(0.21, 1.02, 0.73, 1.0, re);
            (-20.0 * (1.0 - e), -18.0 + 26.0 * e.clamp(0.0, 1.0), (0.35 + 0.65 * re).clamp(0.0, 1.0))
        };
        let icon = render_toast_icon(t.kind, now.saturating_duration_since(t.icon_at).as_secs_f32(), is_light, p);
        let pad_x = if icon.is_some() { 12.0 } else { 14.0 };
        let max_w = (app.layout.win_w - 32.0).clamp(240.0, 520.0);
        let is_update = t.kind == ToastKind::Update;
        let pad_r = if t.closable { 30.0 } else { pad_x };
        div()
            .id(("hot-toast", id))
            .relative()
            .mt(p.px(mt))
            .mb(p.px(mb))
            .max_w(p.px(max_w))
            .pl(p.px(pad_x))
            .pr(p.px(pad_r))
            .py(p.px(9.0))
            .rounded(p.r(8.0))
            .overflow_hidden()
            .bg(p.toast_bg)
            .border(p.bw())
            .border_color(if is_update { p.badge_border } else { border })
            .opacity(opacity)
            .shadow(vec![
                BoxShadow {
                    color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: sh_a * opacity }.into(),
                    offset: point(px(0.0), px(3.0)),
                    blur_radius: px(10.0),
                    spread_radius: px(0.0),
                },
                BoxShadow {
                    color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: sh_b * opacity }.into(),
                    offset: point(px(0.0), px(3.0)),
                    blur_radius: px(3.0),
                    spread_radius: px(0.0),
                },
            ])
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .cursor_pointer()
            .when_some(icon, |el, ic| el.child(ic))
            .child(
                div()
                    .flex_shrink()
                    .min_w(p.px(0.0))
                    .text_size(p.text(13.2))
                    .line_height(p.px(18.0))
                    .text_color(ink)
                    .child(ClampedToastText::new(normalize_toast_text(&t.message), 2)),
            )
            .when(is_update, |el| {
                el.child(
                    div()
                        .id(("hot-toast-install", id))
                        .flex_shrink_0()
                        .h(p.px(24.0))
                        .px(p.px(10.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .text_size(p.text(12.0))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .child(crate::i18n::t(app.session.locale, "update.install_btn"))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toasts.dismiss(id);
                            this.install_available_update(cx);
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
            })
            .when(t.closable, |el| {
                el.child(
                    div()
                        .id(("hot-toast-close", id))
                        .icon_tip(crate::i18n::t(app.session.locale, "tip.close"), p)
                        .absolute()
                        .top(p.px(5.0))
                        .right(p.px(5.0))
                        .size(p.px(20.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toasts.dismiss(id);
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toasts.dismiss(id);
                cx.notify();
            }))
    });

    let peeks = (1..live.min(STACK_AFTER)).map(|k| {
        let k = k as f32;
        div()
            .w(gpui::relative(1.0 - 0.06 * k))
            .h(p.px(7.0))
            .mt(p.px(if k == 1.0 { -8.0 } else { -1.0 }))
            .rounded_b(p.r(8.0))
            .bg(p.toast_bg)
            .border(p.bw())
            .border_t_0()
            .border_color(border)
            .opacity(1.0 - 0.3 * k)
    });

    let toaster = div()
        .id("orbis-toaster")
        .absolute()
        .top(p.px(52.0))
        .right(p.px(16.0))
        .flex()
        .flex_col()
        .items_end()
        .when(app.toasts.expanded, |el| el.max_h(p.px((app.layout.win_h - 80.0).max(120.0))).overflow_y_scroll())
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.toasts.expanded = *hovered;
            cx.notify();
        }));
    if stacked {
        toaster
            .child(
                div().id("orbis-toast-stack").flex().flex_col().items_center().children(cards).children(peeks).child(
                    div()
                        .mt(p.px(4.0))
                        .px(p.px(8.0))
                        .py(p.px(2.0))
                        .rounded(p.r(999.0))
                        .bg(p.toast_bg)
                        .text_size(p.text(11.0))
                        .text_color(p.muted)
                        .child(format!("+{}", live - 1)),
                ),
            )
            .into_any_element()
    } else {
        toaster.children(cards).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_curves_match_react_hot_toast_overshoot_and_bounds() {
        assert_eq!(cubic_bezier(0.21, 1.02, 0.73, 1.0, 0.0), 0.0);
        assert_eq!(cubic_bezier(0.21, 1.02, 0.73, 1.0, 1.0), 1.0);
        assert!(cubic_bezier(0.175, 0.885, 0.32, 1.275, 0.65) > 1.0);
        let exit_mid = cubic_bezier(0.06, 0.71, 0.55, 1.0, 0.5);
        assert!(exit_mid > 0.6 && exit_mid < 0.99);
    }
}
