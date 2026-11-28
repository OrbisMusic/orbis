use super::render_vu_strip;
use crate::assets::icon_svg;
use crate::i18n::locale_name;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::wave_canvas::render_volume_bar;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, WindowControlArea, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgba,
};

pub fn render_titlebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let eff_vol = if app.session.muted {
        0
    } else {
        app.session.volume
    };
    let loc = app.session.locale;
    let is_light = app.session.color_mode.is_light();
    let menu_open = app.avatar_menu_open;
    let layout = app.layout;
    let show_sidebar = layout.sidebar_pinned();
    let compact_toggle = layout.is_compact_window() && app.session.slots.show_sidebar;
    let drawer_open = layout.sidebar_overlay();
    let show_vu = app.session.slots.show_vu_strip && layout.show_vu_in_titlebar();
    let z = p.m.zoom;
    div()
        .id("orbis-titlebar")
        .absolute()
        .top_0()
        .left(px(76.0))
        .right_0()
        .h(p.px(42.0))
        .flex()
        .items_center()
        .window_control_area(WindowControlArea::Drag)
        .bg(rgba(0x00000000))
        .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, cx| {
            if ev.click_count >= 2 {
                window.zoom_window();
                cx.stop_propagation();
            }
        })
        .child(
            div()
                .h_full()
                .pl(p.px(6.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .when(show_sidebar, |el| {
                    el.w(px((layout.sidebar_w * z - 76.0).max(0.0)))
                })
                .when(!show_sidebar, |el| el.pr(p.px(12.0)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .when(compact_toggle, |el| {
                            el.child(
                                div()
                                    .id("topbar-drawer-toggle")
                                    .size(p.px(28.0))
                                    .rounded(p.r(999.0))
                                    .when(drawer_open, |s| s.bg(p.active_glass))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg(
                                        "panel-left",
                                        14.0 * z,
                                        if drawer_open { p.accent } else { p.subtle },
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.compact_sidebar_open = !this.compact_sidebar_open;
                                        if !this.compact_sidebar_open {
                                            this.close_output_picker();
                                        }
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(
                            div()
                                .id("topbar-mode")
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(
                                    if is_light { "moon" } else { "sun" },
                                    13.5 * z,
                                    p.accent,
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_color_mode();
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("topbar-lang")
                                .h(p.px(28.0))
                                .px(p.px(9.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .gap(p.px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("globe", 13.0 * z, p.accent))
                                .child(
                                    div()
                                        .text_size(p.text(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(loc.code().to_uppercase()),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.session.locale = this.session.locale.next();
                                    this.persist();
                                    this.notify_toast(locale_name(this.session.locale));
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("topbar-mini")
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("mini-player", 14.0 * z, p.accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.enter_mini_player();
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .h_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(p.canvas, 0.0),
                    linear_color_stop(Rgba { a: 0.0, ..p.canvas }, 1.0),
                ))
                .when(show_sidebar, |el| el.pl(p.px(layout.main_pad_x)))
                .pr(p.px(16.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .when(show_vu, |el| el.child(render_vu_strip(app, p))),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(6.0))
                                .pr(p.px(4.0))
                                .child(
                                    div()
                                        .id("titlebar-mute")
                                        .size(p.px(28.0))
                                        .rounded(p.r(999.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(p.active_glass))
                                        .child(icon_svg(
                                            if eff_vol == 0 { "volume-x" } else { "volume-2" },
                                            15.0 * z,
                                            p.subtle,
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_mute();
                                            cx.notify();
                                        })),
                                )
                                .child(render_volume_bar(eff_vol, p, cx)),
                        )
                        .child(
                            div()
                                .id("topbar-avatar")
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .when(menu_open, |el| el.bg(p.active_glass))
                                .border(p.bw())
                                .border_color(if menu_open { p.accent } else { p.badge_border })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .text_size(p.text(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("H")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.avatar_menu_open = !this.avatar_menu_open;
                                    this.avatar_submenu = None;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}
