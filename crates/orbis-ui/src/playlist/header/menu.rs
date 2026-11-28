use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, rgb, rgba,
};

pub(super) fn render_playlist_menu_btn(
    app: &OrbisApp,
    key: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let open = app.playlist_view.header_menu_open;
    let (k_q, k_ren, k_dup, k_ded, k_del) = (
        key.to_string(),
        key.to_string(),
        key.to_string(),
        key.to_string(),
        key.to_string(),
    );

    let item = |id: &'static str,
                ico: &'static str,
                lbl: &'static str,
                danger: bool,
                action: Box<dyn Fn(&mut OrbisApp)>,
                cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
        div()
            .id(id)
            .w_full()
            .px(p.px(10.0))
            .py(p.px(7.5))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .gap(p.px(9.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
            .child(div().text_size(p.text(12.6)).text_color(tone).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                action(this);
                cx.notify();
            }))
    };

    let pop = open.then(|| {
        let card = div()
            .id("pl-header-popover")
            .absolute()
            .top(p.px(44.0))
            .right_0()
            .w(p.px(214.0))
            .p(p.px(6.0))
            .rounded(p.r(12.0))
            .bg(p.modal)
            .border(p.bw())
            .border_color(p.edge)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(p.px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(item(
                "ph-q",
                "list-music",
                t(loc, "tracks.add_all_queue"),
                false,
                Box::new(move |a| a.enqueue_playlist(&k_q)),
                cx,
            ))
            .child(item(
                "ph-ren",
                "pencil",
                t(loc, "playlist.rename"),
                false,
                Box::new(move |a| a.begin_playlist_rename(&k_ren)),
                cx,
            ))
            .child(item(
                "ph-dup",
                "copy",
                t(loc, "playlist.duplicate"),
                false,
                Box::new(move |a| a.duplicate_playlist(&k_dup)),
                cx,
            ))
            .child(item(
                "ph-ded",
                "check",
                t(loc, "playlist.remove_dupes"),
                false,
                Box::new(move |a| a.dedupe_playlist(&k_ded)),
                cx,
            ))
            .child(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge))
            .child(item(
                "ph-del",
                "trash-2",
                t(loc, "playlist.delete"),
                true,
                Box::new(move |a| a.delete_playlist(&k_del)),
                cx,
            ));
        deferred(card).with_priority(3)
    });

    div()
        .relative()
        .child(
            div()
                .id("pl-header-menu-btn")
                .size(p.px(38.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(if open { p.accent } else { p.edge })
                .bg(if open {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(
                    "ellipsis",
                    16.0 * p.m.zoom,
                    if open { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.playlist_view.row_menu_idx = None;
                    this.playlist_view.header_menu_open = !this.playlist_view.header_menu_open;
                    cx.notify();
                })),
        )
        .when_some(pop, |el, card| el.child(card))
        .into_any_element()
}
