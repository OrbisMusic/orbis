use super::*;
use crate::region_views::Dirty;

pub(super) fn render_header(
    app: &OrbisApp,
    summary_text: &str,
    history_count: usize,
    upcoming_count: usize,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let menu_open = app.queue_ui.header_menu_open;
    let compact = app.layout.content_w < 620.0;
    let bar = div()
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
                        .child(div().text_size(p.text(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.queue")))
                        .child(div().px(p.px(1.0)).text_size(p.text(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(div().pb(p.px(8.5)).text_size(p.text(13.6)).text_color(p.subtle).child(summary_text.to_string())),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .when(app.queue.can_undo, |el| {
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
                            .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "queue.undo")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.undo_queue_change();
                                this.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
                            })),
                    )
                })
                .child(
                    div()
                        .id("q-btn-clear-up")
                        .when(compact, |el| el.icon_tip(t(loc, "queue.clear_upcoming"), p))
                        .h(p.px(30.0))
                        .px(p.px(if compact { 8.0 } else { 11.0 }))
                        .rounded(p.r(8.0))
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .when(upcoming_count > 0, |el| el.cursor_pointer().hover(|s| s.bg(p.active_glass)))
                        .when(upcoming_count == 0, |el| el.opacity(0.42))
                        .child(icon_svg("x", 13.5 * p.m.zoom, p.subtle))
                        .when(!compact, |el| {
                            el.child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "queue.clear_upcoming")))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if upcoming_count > 0 {
                                this.clear_upcoming();
                                this.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
                            }
                        })),
                )
                .child(toolbar_icon_btn(
                    "q-btn-repeat",
                    if app.session.repeat == RepeatMode::One { "repeat-1" } else { "repeat" },
                    t(app.session.locale, "tip.repeat"),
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
                    t(app.session.locale, "genres.shuffle"),
                    app.session.shuffle,
                    p,
                    OrbisApp::toggle_shuffle,
                    cx,
                ))
                .child(
                    div()
                        .relative()
                        .child(
                            menu_btn("q-btn-more", 32.0, false, menu_open, p, cx, |this| {
                                this.queue_ui.close_menus();
                                this.queue_ui.header_menu_open = true;
                            })
                            .icon_tip(t(loc, "tip.more"), p),
                        )
                        .when(menu_open, |el| el.child(render_header_popover(app, history_count, p, cx))),
                ),
        );
    bar.into_any_element()
}

pub(super) fn render_section_divider(app: &OrbisApp, history_count: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
        .child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "queue.upcoming")))
        .child(div().flex_1().h(p.px(1.0)).bg(p.edge))
        .child(
            div()
                .id("q-toggle-history")
                .px(p.px(8.0))
                .py(p.px(3.0))
                .rounded(p.r(6.0))
                .text_size(p.text(11.6))
                .text_color(if history_count > 0 { p.subtle } else { p.muted })
                .when(history_count > 0, |el| el.cursor_pointer().hover(|s| s.bg(p.active_glass).text_color(p.ink)))
                .child(right_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if history_count > 0 {
                        this.queue_ui.show_history = !this.queue_ui.show_history;
                        this.invalidate(Dirty::queue_page(), cx);
                    }
                })),
        )
        .into_any_element()
}
