use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, CursorStyle, Div, InteractiveElement, MouseButton, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{Track, format_clock};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_row_controls(
    row: Stateful<Div>,
    tr: &Track,
    slot: usize,
    liked: bool,
    menu_open: bool,
    is_upcoming: bool,
    mono: SharedString,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Stateful<Div> {
    let z = p.m.zoom;
    let tid_like = tr.id.clone();
    row.child(
        div()
            .w(p.px(44.0))
            .font_family(mono)
            .text_size(p.text(12.2))
            .text_color(p.muted)
            .flex_shrink_0()
            .child(format_clock(tr.duration)),
    )
    .child(
        div()
            .id(SharedString::from(format!("q-like-{slot}")))
            .size(p.px(30.0))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(
                if liked { "heart-fill" } else { "heart" },
                15.0 * z,
                if liked { p.accent } else { p.subtle },
            ))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_like(&tid_like);
                cx.notify();
            })),
    )
    .child(
        div()
            .id(SharedString::from(format!("q-opt-{slot}")))
            .size(p.px(30.0))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(menu_open, |el| el.bg(p.active_glass))
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(
                "ellipsis",
                15.5 * z,
                if menu_open { p.accent } else { p.subtle },
            ))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.queue_ui.header_menu_open = false;
                this.queue_ui.radio_menu_open = false;
                this.queue_ui.row_menu_slot = if this.queue_ui.row_menu_slot == Some(slot) {
                    None
                } else {
                    Some(slot)
                };
                cx.notify();
            })),
    )
    .child(
        div()
            .w(p.px(26.0))
            .h(p.px(30.0))
            .rounded(p.r(6.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .when(is_upcoming, |el| {
                el.cursor(CursorStyle::OpenHand)
                    .hover(|s| s.bg(p.active_glass))
            })
            .when(!is_upcoming, |el| el.opacity(0.32))
            .child(icon_svg(
                "grip-vertical",
                15.0 * z,
                if is_upcoming { p.accent } else { p.muted },
            )),
    )
}
