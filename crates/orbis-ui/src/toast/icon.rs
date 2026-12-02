use super::ToastKind;
use super::queue::{ICON_DELAY_SECS, ICON_POP_SECS};
use crate::assets::{icon_svg, render_spinner};
use crate::theme::Palette;
use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, prelude::*, rgb, rgba};

pub(super) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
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

pub(super) fn render_toast_icon(kind: ToastKind, icon_secs: f32, is_light: bool, p: Palette) -> Option<AnyElement> {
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
