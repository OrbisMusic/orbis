//! Settings under a small player: a panel made of what the player is made of, in the same window.

use super::Look;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, px, rgb, rgba,
};

/// Size of the panel and its distance from the player, before zoom.
pub const W: f32 = 700.0;
pub const H: f32 = 440.0;
pub const GAP: f32 = 6.0;
const BAR_H: f32 = 24.0;

pub fn render(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // Corner radius, width of the case around the page, the bar from top to bottom, its lettering and the edge.
    let (radius, rim, top, bottom, ink, edge) = match app.mini_player.look {
        Look::Steel => (0.0, 0.0, rgb(0xe4_e4e4), rgb(0x9d_9d9d), rgb(0x3d_3f43), rgb(0x1c_1c1c)),
        Look::Boombox | Look::Pocket => (14.0, 7.0, rgb(0xf4_f4f4), rgb(0xa9_a9a9), rgb(0x4e_4e4e), rgb(0x6b_6b6b)),
        Look::Head => (14.0, 7.0, rgb(0xa6_ee3a), rgb(0x58_b00b), rgb(0x12_3202), rgb(0x1e_5203)),
        Look::Own { .. } => (10.0, 0.0, p.raised, p.raised, p.ink, p.edge),
    };
    let bar = div()
        .id("mini-page-bar")
        .relative()
        .h(p.px(BAR_H))
        .flex_shrink_0()
        .rounded_t(p.px(radius))
        .bg(linear_gradient(180.0, linear_color_stop(top, 0.0), linear_color_stop(bottom, 1.0)))
        .flex()
        .items_center()
        .justify_center()
        .text_size(p.text(12.0))
        .font_weight(FontWeight::BOLD)
        .text_color(ink)
        .child(t(loc, "settings.title"))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, _| this.grab_window(window)))
        .child(
            div()
                .id("mini-page-close")
                .icon_tip(t(loc, "tip.close"), p)
                .absolute()
                .right(p.px(8.0))
                .top(p.px(3.0))
                .size(p.px(18.0))
                .rounded(p.px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x0000_001a)))
                .child(icon_svg("x", 12.0 * p.m.zoom, ink))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_home();
                    this.invalidate(Dirty::Nav, cx);
                })),
        );
    let page = div()
        .flex_1()
        .min_h(px(0.0))
        .mx(p.px(rim))
        .mb(p.px(rim))
        .px(p.px(16.0))
        .overflow_hidden()
        .rounded(p.px((radius - rim).max(0.0)))
        .bg(p.canvas)
        .child(crate::settings::render_settings_page(app, p, cx));
    div()
        .id("mini-page")
        .occlude()
        .absolute()
        .inset_0()
        .rounded(p.px(radius))
        .border_1()
        .border_color(edge)
        .bg(bottom)
        .flex()
        .flex_col()
        .child(bar)
        .child(page)
        .into_any_element()
}
