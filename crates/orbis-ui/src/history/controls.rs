use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, px, rgb, rgba,
};

pub(super) fn render_filter_control(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let st = &app.history_view;
    if st.filter_active || !st.filter.is_empty() {
        return div()
            .id("history-filter-box")
            .w(p.px(210.0))
            .h(p.px(32.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if st.filter_active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg(
                "search",
                13.0 * z,
                if st.filter_active { p.accent } else { p.muted },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .text_color(if st.filter.is_empty() { p.muted } else { p.ink })
                            .truncate()
                            .child(if st.filter.is_empty() {
                                t(loc, "history.filter_placeholder").to_string()
                            } else {
                                st.filter.clone()
                            }),
                    )
                    .when(st.filter_active, |el| {
                        el.child(
                            div()
                                .ml(p.px(1.0))
                                .w(p.px(1.5))
                                .h(p.px(13.0))
                                .bg(p.accent)
                                .flex_shrink_0(),
                        )
                    }),
            )
            .child(
                div()
                    .id("history-filter-clear")
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * z, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.history_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_view.filter_active = true;
                cx.notify();
            }))
            .into_any_element();
    }
    div()
        .id("history-filter-btn")
        .size(p.px(32.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("search", 14.0 * z, p.subtle))
        .on_click(cx.listener(|this, _, _, cx| {
            this.history_view.close_menus();
            this.history_view.filter_active = true;
            cx.notify();
        }))
        .into_any_element()
}

pub(super) fn render_header_menu_btn(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let open = app.history_view.header_menu_open;
    let menu_item = |id: &'static str,
                     ico: &'static str,
                     lbl: &'static str,
                     danger: bool,
                     action: fn(&mut OrbisApp),
                     cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
        div()
            .id(id)
            .w_full()
            .px(p.px(10.0))
            .py(p.px(7.5))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .gap(p.px(9.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 14.0 * z, ico_tone))
            .child(div().text_size(p.text(12.6)).text_color(tone).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                action(this);
                cx.notify();
            }))
    };

    let popover = open.then(|| {
        let card = div()
            .id("history-header-popover")
            .absolute()
            .top(p.px(38.0))
            .right_0()
            .w(p.px(214.0))
            .p(p.px(6.0))
            .rounded(p.r(12.0))
            .bg(p.modal)
            .border(p.bw())
            .border_color(p.edge)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(p.px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(menu_item(
                "hh-play",
                "play-fill",
                t(loc, "history.play_recent"),
                false,
                |a| a.play_history_all(false),
                cx,
            ))
            .child(menu_item(
                "hh-shuf",
                "shuffle",
                t(loc, "history.shuffle_history"),
                false,
                |a| a.play_history_all(true),
                cx,
            ))
            .child(menu_item(
                "hh-save",
                "plus",
                t(loc, "history.save_playlist"),
                false,
                OrbisApp::save_history_as_playlist,
                cx,
            ))
            .child(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge))
            .child(menu_item(
                "hh-clear",
                "trash-2",
                t(loc, "history.clear_all"),
                true,
                OrbisApp::clear_play_history,
                cx,
            ));
        deferred(card).with_priority(3)
    });

    div()
        .relative()
        .child(
            div()
                .id("history-header-menu-btn")
                .size(p.px(32.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(if open { p.accent } else { p.edge })
                .bg(if open {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(
                    "ellipsis",
                    16.0 * z,
                    if open { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.history_view.row_menu_id = None;
                    this.history_view.header_menu_open = !this.history_view.header_menu_open;
                    cx.notify();
                })),
        )
        .when_some(popover, |el, pop| el.child(pop))
        .into_any_element()
}
