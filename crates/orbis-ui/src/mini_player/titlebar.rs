use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, WindowControlArea, div, prelude::*,
    px, rgba,
};

pub fn render_mini_titlebar(
    app: &OrbisApp,
    hud_label: Option<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let sticky = app.mini_player.sticky;
    let is_muted = app.session.muted || app.session.volume == 0;
    let sticky_border = if sticky {
        Rgba {
            a: 0.65,
            ..p.accent
        }
    } else {
        p.hairline
    };

    div()
        .id("mini-titlebar")
        .w_full()
        .h(p.px(28.0))
        .pt(p.px(6.0))
        .pb(p.px(2.0))
        .pl(px(74.0))
        .pr(p.px(10.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(6.0))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.exit_mini_player();
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .h(p.px(20.0))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .when_some(hud_label, |el, text| {
                    el.child(
                        div()
                            .h(p.px(18.0))
                            .px(p.px(7.0))
                            .rounded(p.r(999.0))
                            .bg(p.active_glass)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .font_family(app.engine_ui.theme_metrics.mono_font.clone())
                                    .text_size(p.text(9.6))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .truncate()
                                    .child(text),
                            ),
                    )
                })
                .when(is_muted, |el| {
                    el.child(
                        div()
                            .id("mini-muted-badge")
                            .h(p.px(18.0))
                            .px(p.px(5.5))
                            .rounded(p.r(999.0))
                            .bg(p.card_glass)
                            .border(p.bw())
                            .border_color(p.hairline)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(icon_svg("volume-x", 10.5 * z, p.subtle))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_mini_mute();
                                cx.notify();
                            })),
                    )
                }),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(p.px(4.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("mini-sticky-btn")
                        .h(p.px(20.0))
                        .px(p.px(7.5))
                        .rounded(p.r(999.0))
                        .bg(if sticky {
                            p.active_glass
                        } else {
                            rgba(0x00000000)
                        })
                        .border(p.bw())
                        .border_color(sticky_border)
                        .flex()
                        .items_center()
                        .gap(p.px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.badge_border))
                        .child(icon_svg(
                            if sticky { "pin-fill" } else { "pin" },
                            10.5 * z,
                            if sticky { p.accent } else { p.subtle },
                        ))
                        .child(
                            div()
                                .text_size(p.text(9.8))
                                .font_weight(if sticky {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if sticky { p.accent } else { p.subtle })
                                .child(t(loc, if sticky { "mini.pinned" } else { "mini.pin" })),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_sticky();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("mini-expand-btn")
                        .size(p.px(20.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("maximize-2", 11.0 * z, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.exit_mini_player();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
