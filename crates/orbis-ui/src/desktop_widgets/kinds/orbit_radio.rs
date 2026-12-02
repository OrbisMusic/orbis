//! Orbit Radio: a large orbit toggle for `session.orbit_radio`; while on, the next queued tracks.

use super::WidgetCtx;
use super::up_next::{row, upcoming_slots};
use crate::assets::icon_svg;
use crate::desktop_widgets::model::WidgetSize;
use crate::i18n::t;
use gpui::{
    Animation, AnimationExt, AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, Transformation,
    div, percentage, px,
};
use std::time::Duration;

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let k = ctx.ink;
    let app = ctx.app;
    let on = app.session.orbit_radio;
    let loc = app.session.locale;
    let ring = if ctx.size() == WidgetSize::S { 74.0 } else { 86.0 };
    let orbit_icon = gpui::svg().path("icons/orbit.svg").size(px(ring * 0.5)).text_color(if on { k.accent } else { k.subtle });
    let icon: AnyElement = if on && app.is_playing() {
        orbit_icon
            .with_animation("orbit-spin", Animation::new(Duration::from_secs(6)).repeat(), |el, t| {
                el.with_transformation(Transformation::rotate(percentage(t)))
            })
            .into_any_element()
    } else {
        orbit_icon.into_any_element()
    };
    let toggle = div()
        .id("orbit-toggle")
        .size(px(ring))
        .rounded(px(ring))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .border_2()
        .border_color(if on { k.accent } else { k.track })
        .bg(if on { Rgba { a: 0.16, ..k.accent } } else { k.track })
        .hover(|s| s.border_color(k.accent))
        .on_click(ctx.act(|a| a.toggle_orbit_radio()))
        .child(icon);
    let label = div()
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if on { k.accent } else { k.subtle })
        .child(t(loc, if on { "widgets.orbit_on" } else { "widgets.orbit_off" }));
    if ctx.size() == WidgetSize::S {
        return div().size_full().flex().flex_col().items_center().justify_center().gap(px(10.0)).child(toggle).child(label).into_any_element();
    }
    let list_w = ctx.w - ring - 24.0 - 16.0;
    let n = if ctx.size() == WidgetSize::L { 6 } else { 2 };
    let upcoming = if on { upcoming_slots(app.queue.len as usize, app.queue.slot as usize, n) } else { Vec::new() };
    div()
        .size_full()
        .p(px(12.0))
        .flex()
        .items_center()
        .gap(px(16.0))
        .child(div().flex().flex_col().items_center().gap(px(8.0)).child(toggle).child(label))
        .child(
            div()
                .w(px(list_w))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(icon_svg("sparkles", 11.0, k.subtle))
                        .child(div().text_size(px(10.0)).text_color(k.subtle).child(t(loc, "widgets.orbit_next"))),
                )
                .children(upcoming.into_iter().filter_map(|s| row(ctx, s, list_w, true))),
        )
        .into_any_element()
}
