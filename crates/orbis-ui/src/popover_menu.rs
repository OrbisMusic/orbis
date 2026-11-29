//! Shared "⋯" button + dropdown menu look, so every row/header menu renders the same.
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Corner, anchored, deferred, div, prelude::*, rgb, rgba,
};

const DANGER: u32 = 0xf87171;

/// Round "⋯" trigger. `bordered` for page headers, plain for table rows.
pub(crate) fn ellipsis_btn(id: impl Into<SharedString>, size: f32, bordered: bool, open: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id.into())
        .size(p.px(size)).rounded(p.r(999.0)).flex_shrink_0()
        .bg(if open { p.active_glass } else { rgba(0x00000000) })
        .when(bordered, |el| el.border(p.bw()).border_color(if open { p.accent } else { p.edge }))
        .flex().items_center().justify_center().cursor_pointer()
        .hover(move |s| if bordered { s.bg(p.active_glass).border_color(p.accent) } else { s.bg(p.active_glass) })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if open { p.accent } else { p.subtle }))
}

/// Dropdown card body; place it with `anchored_menu`.
pub(crate) fn menu_card(id: impl Into<SharedString>, p: Palette) -> Stateful<Div> {
    div()
        .id(id.into())
        .w(p.px(240.0)).p(p.px(6.0))
        .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Floats `card` off the enclosing `relative()` box, whose top edge must be the button's top.
/// The pivot is the button's right edge at mid-height, with a half-button + 4px spacer on both
/// sides of the card: below the button by default, and when that overflows the window gpui's
/// anchored flips to the bottom corner so the card hangs just above the button. Flips left/right too.
pub(crate) fn anchored_menu(btn_h: f32, card: Stateful<Div>, p: Palette) -> AnyElement {
    let gap = btn_h / 2.0 + 4.0;
    let column = div()
        .flex().flex_col().items_end()
        .child(div().h(p.px(gap)))
        .child(card)
        .child(div().h(p.px(gap)));
    div()
        .absolute().top(p.px(btn_h / 2.0)).right_0()
        .child(deferred(anchored().anchor(Corner::TopRight).child(column)).with_priority(3))
        .into_any_element()
}

pub(crate) fn menu_sep(p: Palette) -> AnyElement {
    div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element()
}

pub(crate) fn menu_item(
    id: impl Into<SharedString>,
    ico: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let tone = if danger { rgb(DANGER) } else { p.ink };
    let ico_tone = if danger { rgb(DANGER) } else { p.accent };
    div()
        .id(id.into())
        .w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
        .flex().items_center().gap(p.px(9.0)).cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(tone).truncate().child(label.into()))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}
