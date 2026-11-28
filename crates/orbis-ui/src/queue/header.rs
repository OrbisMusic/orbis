use super::menu::{render_header_popover, toolbar_icon_btn};
use crate::assets::icon_svg;
use crate::i18n::{repeat_toast, t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::RepeatMode;

pub(super) fn render_header(
    app: &OrbisApp,
    summary_text: &str,
    history_count: usize,
    upcoming_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let menu_open = app.queue_ui.header_menu_open;
    let compact = app.layout.content_w < 620.0;
    let mut bar = div()
        .relative()
        .mt(p.px(42.0))
        .min_h(p.px(58.0))
        .pt(p.px(8.0))
        .mb(p.px(14.0))
        .pb(p.px(14.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .gap_x(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "nav.queue")),
                        )
                        .child(
                            div()
                                .px(p.px(1.0))
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(
                    div()
                        .pb(p.px(8.5))
                        .text_size(p.text(13.6))
                        .text_color(p.subtle)
                        .child(summary_text.to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .when(app.queue_ui.undo.is_some(), |el| {
                    el.child(
                        div()
                            .id("q-btn-undo")
                            .h(p.px(30.0))
                            .px(p.px(10.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .flex()
                            .items_center()
                            .gap(p.px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .child(icon_svg("undo-2", 13.0 * p.m.zoom, p.accent))
                            .child(
                                div()
                                    .text_size(p.text(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.accent)
                                    .child(t(loc, "queue.undo")),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.undo_queue_change();
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .id("q-btn-clear-up")
                        .h(p.px(30.0))
                        .px(p.px(if compact { 8.0 } else { 11.0 }))
                        .rounded(p.r(8.0))
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .when(upcoming_count > 0, |el| {
                            el.cursor_pointer().hover(|s| s.bg(p.active_glass))
                        })
                        .when(upcoming_count == 0, |el| el.opacity(0.42))
                        .child(icon_svg("x", 13.5 * p.m.zoom, p.subtle))
                        .when(!compact, |el| {
                            el.child(
                                div()
                                    .text_size(p.text(12.8))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.subtle)
                                    .child(t(loc, "queue.clear_upcoming")),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if upcoming_count > 0 {
                                this.clear_upcoming();
                                cx.notify();
                            }
                        })),
                )
                .child(toolbar_icon_btn(
                    "q-btn-repeat",
                    if app.session.repeat == RepeatMode::One {
                        "repeat-1"
                    } else {
                        "repeat"
                    },
                    app.session.repeat != RepeatMode::Off,
                    p,
                    |this| {
                        this.session.repeat = this.session.repeat.next();
                        let lbl = repeat_toast(this.session.locale, this.session.repeat);
                        this.persist();
                        this.notify_toast(lbl);
                    },
                    cx,
                ))
                .child(toolbar_icon_btn(
                    "q-btn-shuffle",
                    "shuffle",
                    app.session.shuffle,
                    p,
                    OrbisApp::toggle_shuffle,
                    cx,
                ))
                .child(
                    div()
                        .id("q-btn-more")
                        .size(p.px(32.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(menu_open, |el| el.bg(p.active_glass))
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            "ellipsis",
                            16.0 * p.m.zoom,
                            if menu_open { p.accent } else { p.subtle },
                        ))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_ui.row_menu_slot = None;
                            this.queue_ui.radio_menu_open = false;
                            this.queue_ui.header_menu_open = !this.queue_ui.header_menu_open;
                            cx.notify();
                        })),
                ),
        );

    if menu_open {
        bar = bar.child(render_header_popover(app, history_count, p, cx));
    }
    bar.into_any_element()
}

pub(super) fn render_section_divider(
    app: &OrbisApp,
    history_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let right_label: SharedString = if history_count == 0 {
        t(loc, "queue.no_history").into()
    } else if app.queue_ui.show_history {
        t(loc, "queue.hide_history").into()
    } else {
        let n = history_count.to_string();
        tf(loc, "queue.show_history", &[("n", &n)]).into()
    };

    div()
        .mb(p.px(8.0))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .text_size(p.text(11.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.subtle)
                .child(t(loc, "queue.upcoming")),
        )
        .child(div().flex_1().h(p.px(1.0)).bg(p.edge))
        .child(
            div()
                .id("q-toggle-history")
                .px(p.px(8.0))
                .py(p.px(3.0))
                .rounded(p.r(6.0))
                .text_size(p.text(11.6))
                .text_color(if history_count > 0 { p.subtle } else { p.muted })
                .when(history_count > 0, |el| {
                    el.cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                })
                .child(right_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if history_count > 0 {
                        this.queue_ui.show_history = !this.queue_ui.show_history;
                        cx.notify();
                    }
                })),
        )
        .into_any_element()
}
