use super::super::table_header::{COL_HEART_W, COL_OPT_W};
use crate::assets::icon_svg;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, div, rgba,
};
use orbis_types::Track;

pub(super) fn like_cell(tr: &Track, liked: bool, p: Palette, cx: &mut Context<OrbisApp>) -> Div {
    let z = p.m.zoom;
    let tid_like = tr.id.clone();
    div()
        .w(p.px(COL_HEART_W))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id(SharedString::from(format!("tr-like-{}", tr.id)))
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(
                    if liked { "heart-fill" } else { "heart" },
                    15.5 * z,
                    if liked {
                        p.accent
                    } else {
                        Rgba {
                            a: 0.48,
                            ..p.accent
                        }
                    },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_like(&tid_like);
                    cx.notify();
                })),
        )
}

pub(super) fn options_cell(
    tr: &Track,
    in_later: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let z = p.m.zoom;
    let (tid_later, tid_opt) = (tr.id.clone(), tr.id.clone());
    div()
        .w(p.px(COL_OPT_W))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(4.0))
        .child(
            div()
                .id(SharedString::from(format!("tr-later-{}", tr.id)))
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .bg(if in_later {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(
                    "clock-check",
                    15.0 * z,
                    if in_later { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_listen_later_track(&tid_later);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("tr-opt-{}", tr.id)))
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("ellipsis", 16.0 * z, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.close_popovers();
                    this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                    cx.notify();
                })),
        )
}
