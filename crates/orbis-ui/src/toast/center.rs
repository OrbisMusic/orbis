//! Notification center: the bell next to the avatar and its inbox panel, fed by every settled toast.

use super::ToastKind;
use super::queue::RING_SECS;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, Transformation, div, prelude::*,
    radians,
};
use orbis_types::LocaleId;
use std::time::Instant;

mod panel;
mod row;
#[cfg(test)]
mod tests;

pub use panel::render_notif_panel;

pub(super) fn ago(loc: LocaleId, secs: u64) -> String {
    let n = |v: u64| v.to_string();
    match secs {
        0..60 => t(loc, "notif.just_now").to_string(),
        60..3600 => tf(loc, "notif.min_ago", &[("n", &n(secs / 60))]),
        3600..86_400 => tf(loc, "notif.hour_ago", &[("n", &n(secs / 3600))]),
        _ => tf(loc, "notif.day_ago", &[("n", &n(secs / 86_400))]),
    }
}

pub(super) fn kind_style(kind: ToastKind, p: Palette) -> (&'static str, Rgba) {
    match kind {
        ToastKind::Success => ("check", p.success),
        ToastKind::Error => ("x", p.danger),
        ToastKind::Update => ("download", p.accent),
        ToastKind::Blank | ToastKind::Loading => ("info", p.subtle),
    }
}

pub fn render_notif_bell(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let open = app.notif_open;
    let unread = app.toasts.unread_count();
    let has_error = app.toasts.inbox.iter().any(|e| e.unread && e.kind == ToastKind::Error);
    let ring = app.toasts.ring_secs(now);
    // Damped swing, like a struck bell: fast wobble that settles before RING_SECS.
    let (angle, halo) = ring.map_or((0.0, 0.0), |s| {
        let decay = (1.0 - s / RING_SECS).max(0.0);
        (0.42 * (s * 22.0).sin() * decay * decay, decay)
    });
    let badge_bg = if has_error { p.danger } else { p.accent };
    div()
        .id("topbar-notif")
        .icon_tip(t(app.session.locale, "tip.notifications"), p)
        .relative()
        .size(p.px(28.0))
        .rounded(p.r(999.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(open, |el| el.bg(p.active_glass))
        .when(halo > 0.0, |el| el.bg(Rgba { a: 0.22 * halo, ..badge_bg }))
        .hover(|s| s.bg(p.active_glass))
        .active(|s| s.opacity(0.7))
        .child(
            icon_svg(if unread > 0 { "bell-dot" } else { "bell" }, 15.0 * p.m.zoom, if open || unread > 0 { p.accent } else { p.subtle })
                .with_transformation(Transformation::rotate(radians(angle))),
        )
        .when(unread > 0 && !open, |el| {
            el.child(
                div()
                    .absolute()
                    .top(p.px(-3.0))
                    .right(p.px(-4.0))
                    .min_w(p.px(16.0))
                    .h(p.px(16.0))
                    .px(p.px(4.0))
                    .rounded(p.r(999.0))
                    // Canvas-coloured ring cuts the badge out of the bell like a native app badge.
                    .bg(badge_bg)
                    .border_2()
                    .border_color(p.canvas)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(p.text(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::rgb(0xffffff))
                    .child(if unread > 9 { "9+".to_string() } else { unread.to_string() }),
            )
        })
        .on_click(cx.listener(|this, _, _, cx| {
            if this.notif_open {
                this.close_notif_panel();
            } else {
                this.close_avatar_menu();
                this.notif_open = true;
            }
            this.invalidate_each([Dirty::Toast, Dirty::Layer(crate::render_counters::LayerKind::Menus)], cx);
        }))
        .into_any_element()
}
