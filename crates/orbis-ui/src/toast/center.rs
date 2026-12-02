//! Notification center: the bell next to the avatar and its inbox panel, fed by every settled toast.

use super::ToastKind;
use super::clamped_text::{ClampedToastText, normalize_toast_text};
use super::queue::{InboxEntry, RING_SECS};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, Transformation,
    div, prelude::*, radians,
};
use orbis_types::LocaleId;
use std::time::Instant;

fn ago(loc: LocaleId, secs: u64) -> String {
    let n = |v: u64| v.to_string();
    match secs {
        0..60 => t(loc, "notif.just_now").to_string(),
        60..3600 => tf(loc, "notif.min_ago", &[("n", &n(secs / 60))]),
        3600..86_400 => tf(loc, "notif.hour_ago", &[("n", &n(secs / 3600))]),
        _ => tf(loc, "notif.day_ago", &[("n", &n(secs / 86_400))]),
    }
}

fn kind_style(kind: ToastKind, p: Palette) -> (&'static str, Rgba) {
    match kind {
        ToastKind::Success => ("check", p.success),
        ToastKind::Error => ("x", p.danger),
        ToastKind::Update => ("download", p.accent),
        ToastKind::Blank | ToastKind::Loading => ("info", p.subtle),
    }
}

pub fn render_notif_bell(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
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
            cx.notify();
        }))
        .into_any_element()
}

fn icon_btn(
    id: &'static str,
    ico: &'static str,
    tip: &'static str,
    enabled: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .icon_tip(tip, p)
        .size(p.px(28.0))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg(ico, 14.5 * p.m.zoom, if enabled { p.subtle } else { Rgba { a: 0.3, ..p.muted } }))
        .when(enabled, |el| {
            el.cursor_pointer().hover(|s| s.bg(p.active_glass)).active(|s| s.opacity(0.7)).on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
        })
        .into_any_element()
}

fn render_row(e: &InboxEntry, loc: LocaleId, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    let id = e.id;
    let (ico, tint) = kind_style(e.kind, p);
    let is_update = e.kind == ToastKind::Update;
    let mut meta = ago(loc, now.saturating_duration_since(e.at).as_secs());
    if e.count > 1 {
        meta.push_str(&format!("  ·  ×{}", e.count));
    }
    div()
        .id(("notif-row", id))
        .group("notif-row")
        .relative()
        .w_full()
        .pl(p.px(10.0))
        .pr(p.px(28.0))
        .py(p.px(10.0))
        .rounded(p.r(10.0))
        .flex()
        .items_start()
        .gap(p.px(11.0))
        .cursor_pointer()
        .when(e.unread, |el| el.bg(Rgba { a: 0.06, ..p.accent }))
        .hover(|s| s.bg(p.active_glass))
        .child(
            div()
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .bg(Rgba { a: 0.14, ..tint })
                .border(p.bw())
                .border_color(Rgba { a: 0.28, ..tint })
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg(ico, 14.0 * p.m.zoom, tint)),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .line_height(p.px(17.5))
                        .text_color(if e.unread { p.ink } else { p.subtle })
                        .when(e.unread, |el| el.font_weight(FontWeight::MEDIUM))
                        .child(ClampedToastText::new(normalize_toast_text(&e.message), 3)),
                )
                .child(div().text_size(p.text(11.0)).text_color(p.muted).child(meta))
                .when(is_update, |el| {
                    el.child(
                        div().flex().child(
                            div()
                                .id(("notif-install", id))
                                .mt(p.px(5.0))
                                .h(p.px(24.0))
                                .px(p.px(12.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .text_size(p.text(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .flex()
                                .items_center()
                                .gap(p.px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .child(icon_svg("download", 12.0 * p.m.zoom, p.primary_ink))
                                .child(t(loc, "update.install_btn"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toasts.dismiss(id);
                                    this.toasts.remove_entry(id);
                                    this.close_notif_panel();
                                    this.install_available_update(cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                })),
                        ),
                    )
                }),
        )
        .when(e.unread, |el| {
            el.child(
                div()
                    .absolute()
                    .top(p.px(14.0))
                    .right(p.px(12.0))
                    .size(p.px(7.0))
                    .rounded(p.r(999.0))
                    .bg(p.accent)
                    .group_hover("notif-row", |s| s.opacity(0.0)),
            )
        })
        .child(
            div()
                .id(("notif-dismiss", id))
                .icon_tip(t(loc, "tip.close"), p)
                .absolute()
                .top(p.px(6.0))
                .right(p.px(5.0))
                .size(p.px(20.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover("notif-row", |s| s.opacity(1.0))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toasts.remove_entry(id);
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(e) = this.toasts.inbox.iter_mut().find(|e| e.id == id) {
                e.unread = false;
            }
            cx.notify();
        }))
        .into_any_element()
}

fn section_label(label: &'static str, p: Palette) -> AnyElement {
    div()
        .px(p.px(10.0))
        .pt(p.px(10.0))
        .pb(p.px(4.0))
        .text_size(p.text(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .child(label.to_uppercase())
        .into_any_element()
}

pub fn render_notif_panel(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let inbox = &app.toasts.inbox;
    let unread = app.toasts.unread_count();
    let (new, earlier): (Vec<_>, Vec<_>) = inbox.iter().partition(|e| e.unread);

    let header = div()
        .px(p.px(16.0))
        .pt(p.px(14.0))
        .pb(p.px(10.0))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(div().text_size(p.text(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "notif.title")))
        .when(unread > 0, |el| {
            el.child(
                div()
                    .h(p.px(19.0))
                    .px(p.px(7.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent)
                    .child(tf(loc, "notif.new_count", &[("n", &unread.to_string())])),
            )
        })
        .child(div().flex_1())
        .child(icon_btn("notif-mark-all", "check-check", t(loc, "notif.mark_all"), unread > 0, p, |a| a.toasts.mark_all_read(), cx))
        .child(icon_btn("notif-clear", "trash-2", t(loc, "notif.clear"), !inbox.is_empty(), p, |a| a.toasts.clear_inbox(), cx));

    let body = if inbox.is_empty() {
        div()
            .py(p.px(38.0))
            .px(p.px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(10.0))
            .child(
                div()
                    .size(p.px(64.0))
                    .rounded(p.r(999.0))
                    .bg(Rgba { a: 0.10, ..p.accent })
                    .border(p.bw())
                    .border_color(Rgba { a: 0.22, ..p.accent })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(p.px(44.0)).rounded(p.r(999.0)).bg(Rgba { a: 0.14, ..p.accent }).flex().items_center().justify_center().child(icon_svg(
                        "bell",
                        20.0 * p.m.zoom,
                        p.accent,
                    ))),
            )
            .child(div().mt(p.px(4.0)).text_size(p.text(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "notif.empty_title")))
            .child(div().max_w(p.px(240.0)).text_center().text_size(p.text(12.0)).line_height(p.px(17.0)).text_color(p.muted).child(t(loc, "notif.empty_body")))
            .into_any_element()
    } else {
        div()
            .id("notif-list")
            .flex_1()
            .min_h(p.px(0.0))
            .overflow_y_scroll()
            .px(p.px(6.0))
            .pb(p.px(8.0))
            .flex()
            .flex_col()
            .gap(p.px(2.0))
            .when(!new.is_empty(), |el| el.child(section_label(t(loc, "notif.section_new"), p)).children(new.iter().map(|e| render_row(e, loc, p, now, cx))))
            .when(!earlier.is_empty(), |el| {
                el.child(section_label(t(loc, "notif.section_earlier"), p)).children(earlier.iter().map(|e| render_row(e, loc, p, now, cx)))
            })
            .into_any_element()
    };

    div()
        .id("notif-backdrop")
        .block_mouse_except_scroll()
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.close_notif_panel();
                cx.notify();
            }),
        )
        .child(
            div()
                .id("notif-card")
                .absolute()
                .top(p.px(46.0))
                .right(p.px(16.0))
                .w(p.px(372.0))
                .max_h(p.px((app.layout.win_h - 120.0).max(220.0)))
                .rounded(p.r(16.0))
                .overflow_hidden()
                .bg(p.modal)
                .border(p.bw())
                .border_color(p.edge)
                .shadow_lg()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(div().h(p.bw()).bg(p.edge))
                .child(body),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ago_buckets() {
        assert_eq!(ago(LocaleId::En, 5), "Just now");
        assert_eq!(ago(LocaleId::En, 125), "2m ago");
        assert_eq!(ago(LocaleId::En, 7200), "2h ago");
        assert_eq!(ago(LocaleId::En, 200_000), "2d ago");
    }
}
