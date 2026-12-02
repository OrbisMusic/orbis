use super::row::render_row;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*,
};
use std::time::Instant;

fn icon_btn(
    id: &'static str,
    ico: &'static str,
    tip: &'static str,
    enabled: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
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
                this.invalidate(Dirty::Toast, cx);
            }))
        })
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

pub fn render_notif_panel(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
                this.invalidate(Dirty::Toast, cx);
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
