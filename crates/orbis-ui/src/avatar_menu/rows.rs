use crate::assets::icon_svg;
use crate::state::{AvatarSubmenu, OrbisApp};
use crate::theme::Palette;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::*,
};

pub(super) fn submenu_row(
    p: Palette,
    active_sub: Option<AvatarSubmenu>,
    id: &'static str,
    ico: &'static str,
    label: &'static str,
    target: AvatarSubmenu,
    cx: &mut Context<OrbisApp>,
) -> impl IntoElement + use<> {
    let z = p.m.zoom;
    let is_open = active_sub == Some(target);
    div()
        .id(id)
        .w_full()
        .px(p.px(10.0))
        .py(p.px(8.5))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .when(is_open, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 15.5 * z, p.accent))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .text_size(p.text(13.0))
                .text_color(p.ink)
                .truncate()
                .child(label),
        )
        .child(icon_svg(
            "chevron-left",
            13.5 * z,
            if is_open { p.accent } else { p.muted },
        ))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered && this.avatar_submenu != Some(target) {
                this.avatar_submenu = Some(target);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.avatar_submenu = Some(target);
            cx.notify();
        }))
}

pub(super) fn action_row(
    p: Palette,
    id: &'static str,
    ico: &'static str,
    label: &'static str,
    on_press: fn(&mut OrbisApp, &mut Context<OrbisApp>),
    cx: &mut Context<OrbisApp>,
) -> impl IntoElement + use<> {
    let z = p.m.zoom;
    div()
        .id(id)
        .w_full()
        .px(p.px(10.0))
        .py(p.px(8.5))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 15.5 * z, p.accent))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .text_size(p.text(13.0))
                .text_color(p.ink)
                .truncate()
                .child(label),
        )
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            if *hovered && this.avatar_submenu.is_some() {
                this.avatar_submenu = None;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.close_avatar_menu();
            on_press(this, cx);
            cx.notify();
        }))
}
