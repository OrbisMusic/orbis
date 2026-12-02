use super::ago;
use super::kind_style;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::toast::ToastKind;
use crate::toast::clamped_text::{ClampedToastText, normalize_toast_text};
use crate::toast::queue::InboxEntry;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::LocaleId;
use std::time::Instant;

pub(super) fn render_row(e: &InboxEntry, loc: LocaleId, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
                                    this.invalidate_each(
                                        [crate::region_views::Dirty::Toast, crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Titlebar)],
                                        cx,
                                    );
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
                    this.invalidate(Dirty::Toast, cx);
                })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(e) = this.toasts.inbox.iter_mut().find(|e| e.id == id) {
                e.unread = false;
            }
            this.invalidate(Dirty::Toast, cx);
        }))
        .into_any_element()
}
