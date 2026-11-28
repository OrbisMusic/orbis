mod nav;
mod playlists;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, div,
};
use nav::render_nav;

pub fn render_sidebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let blur = app.session.slots.sidebar_blur;
    let card_bg = if blur { p.card_glass } else { p.card };
    let z = p.m.zoom;

    div()
        .relative()
        .w(p.px(app.layout.sidebar_w))
        .h_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(if blur { p.rail_glass } else { p.rail })
        .border_r(p.bw())
        .border_color(if blur { p.hairline } else { p.edge })
        .child(
            div()
                .id("brand-home")
                .mt(p.px(42.0))
                .pt(p.px(10.0))
                .pb(p.px(12.0))
                .px(p.px(24.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .child(icon_svg("orbit", 34.0 * z, p.accent))
                .child(
                    div()
                        .text_size(p.text(19.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.ink)
                        .child("O R B I S"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_home();
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("sidebar-search")
                .mx(p.px(14.0))
                .mb(p.px(8.0))
                .h(p.px(32.0))
                .px(p.px(10.0))
                .rounded(p.r(9.0))
                .bg(card_bg)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("search", 13.5 * z, p.muted))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(12.2))
                        .text_color(p.muted)
                        .truncate()
                        .child(t(loc, "topbar.search_placeholder")),
                )
                .child(
                    div()
                        .px(p.px(5.0))
                        .py(p.px(1.0))
                        .rounded(p.r(4.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex_shrink_0()
                        .text_size(p.text(10.0))
                        .text_color(p.subtle)
                        .child("⌘ K"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_avatar_menu();
                    this.input_text.clear();
                    this.modal = Some(ModalKind::Search);
                    cx.notify();
                })),
        )
        .child(render_nav(app, p, cx))
        .child(div().h(p.px(70.0)).flex_shrink_0())
        .child(
            div()
                .id("sidebar-resize-handle")
                .absolute()
                .top(p.px(42.0))
                .bottom_0()
                .right_0()
                .w(p.px(5.0))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.resizing_sidebar = true;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        )
        .into_any_element()
}

/// Compact-window sidebar drawer with a click-to-dismiss backdrop above the player bar.
pub fn render_compact_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let layout = app.layout;
    div()
        .id("compact-sidebar-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom(p.px(layout.player_h))
        .bg(p.backdrop)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.compact_sidebar_open = false;
                this.close_output_picker();
                cx.notify();
            }),
        )
        .child(
            div()
                .h_full()
                .w(p.px(layout.sidebar_w))
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(render_sidebar(app, p, cx)),
        )
        .into_any_element()
}
