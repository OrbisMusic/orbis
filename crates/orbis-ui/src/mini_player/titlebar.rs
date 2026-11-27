use super::state::MiniLayout;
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
    tier_badge: Option<&'static str>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let sticky = app.mini_player.sticky;
    let is_compact = app.mini_player.layout == MiniLayout::Compact;
    let is_live = app.audio.is_playing();
    let bar_h = if is_compact { 34.0 } else { 38.0 };
    let sticky_border = if sticky { Rgba { a: 0.65, ..p.accent } } else { p.hairline };

    div()
        .id("mini-titlebar")
        .w_full().h(px(bar_h)).pl(px(74.0)).pr(px(10.0)).flex_shrink_0()
        .flex().items_center().justify_between().gap(px(6.0))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.toggle_mini_layout();
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
        .child(
            div()
                .flex_1().min_w(px(0.0)).flex().items_center().gap(px(6.0))
                .child(
                    div()
                        .size(px(10.0)).rounded(px(999.0))
                        .bg(if is_live { Rgba { a: 0.22, ..p.accent } } else { rgba(0x00000000) })
                        .flex().items_center().justify_center()
                        .child(div().size(px(5.0)).rounded(px(999.0)).bg(if is_live { p.accent } else { p.muted })),
                )
                .when(is_compact, |el| {
                    el.when_some(tier_badge, |el, badge| {
                        el.child(
                            div()
                                .px(px(6.0)).py(px(1.5)).rounded(px(999.0))
                                .bg(p.badge_bg).border_1().border_color(p.badge_border)
                                .text_size(px(9.2)).font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent).truncate()
                                .child(badge),
                        )
                    })
                }),
        )
        .child(
            div()
                .flex_shrink_0().flex().items_center().gap(px(4.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("mini-sticky-btn")
                        .h(px(24.0)).px(px(8.0)).rounded(px(999.0))
                        .bg(if sticky { p.active_glass } else { rgba(0x00000000) })
                        .border_1().border_color(sticky_border)
                        .flex().items_center().gap(px(4.5)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.badge_border))
                        .child(icon_svg(if sticky { "pin-fill" } else { "pin" }, 11.5, if sticky { p.accent } else { p.subtle }))
                        .child(
                            div()
                                .text_size(px(10.2))
                                .font_weight(if sticky { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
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
                        .id("mini-layout-btn")
                        .size(px(24.0)).rounded(px(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if is_compact { "mini-stage" } else { "mini-compact" }, 13.0, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_layout();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("mini-expand-btn")
                        .size(px(24.0)).rounded(px(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("maximize-2", 12.5, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.exit_mini_player();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
