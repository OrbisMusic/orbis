use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, rgba,
};

/// Header ellipsis button with its deferred actions popover.
pub(super) fn render_menu_btn(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let st = &app.listen_later_view;
    let menu_item = |id: &'static str,
                     icon: &'static str,
                     label: &'static str,
                     danger: bool,
                     action: fn(&mut OrbisApp),
                     cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .h(p.px(32.0))
            .px(p.px(10.0))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .gap(p.px(9.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(
                icon,
                13.5 * z,
                if danger { p.accent } else { p.subtle },
            ))
            .child(
                div()
                    .text_size(p.text(12.4))
                    .text_color(if danger { p.accent } else { p.ink })
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                action(this);
                cx.notify();
            }))
    };

    let menu_open = st.header_menu_open;
    div()
        .relative()
        .child(
            div()
                .id("later-menu-btn")
                .size(p.px(30.0))
                .rounded(p.r(8.0))
                .bg(if menu_open {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(
                    "ellipsis",
                    16.0 * z,
                    if menu_open { p.ink } else { p.subtle },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.listen_later_view.header_menu_open =
                        !this.listen_later_view.header_menu_open;
                    cx.notify();
                })),
        )
        .when(menu_open, |el| {
            let pop = div()
                .id("later-header-popover")
                .absolute()
                .top(p.px(34.0))
                .right_0()
                .w(p.px(210.0))
                .p(p.px(5.0))
                .rounded(p.r(10.0))
                .bg(p.modal)
                .border(p.bw())
                .border_color(p.edge)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(menu_item(
                    "later-m-play",
                    "play-fill",
                    t(loc, "hero.play"),
                    false,
                    |this| this.play_all_listen_later(false),
                    cx,
                ))
                .child(menu_item(
                    "later-m-shuf",
                    "shuffle",
                    t(loc, "genres.shuffle"),
                    false,
                    |this| this.play_all_listen_later(true),
                    cx,
                ))
                .child(menu_item(
                    "later-m-q",
                    "list-music",
                    t(loc, "tracks.add_all_queue"),
                    false,
                    |this| {
                        let ids = this.all_listen_later_track_ids();
                        this.enqueue_listen_later_ids(ids);
                        this.listen_later_view.close_menus();
                    },
                    cx,
                ))
                .child(menu_item(
                    "later-m-pl",
                    "plus",
                    t(loc, "later.save_playlist"),
                    false,
                    |this| this.save_listen_later_as_playlist(),
                    cx,
                ))
                .child(div().my(p.px(3.0)).h(p.px(1.0)).w_full().bg(p.edge))
                .child(menu_item(
                    "later-m-clear",
                    "trash-2",
                    t(loc, "later.clear_all"),
                    true,
                    |this| this.clear_listen_later(),
                    cx,
                ));
            el.child(deferred(pop).with_priority(3))
        })
        .into_any_element()
}
