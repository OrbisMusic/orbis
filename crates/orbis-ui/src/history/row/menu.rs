use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, deferred, div, px, rgb,
};
use orbis_types::Track;

pub(super) fn render_row_menu(
    app: &OrbisApp,
    entry_id: u64,
    tr: &Track,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let liked = app.session.liked.contains(&tr.id);
    let (id_q, id_like, id_pl, alb_key) = (
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.cluster_key(),
    );

    let item = |id: String,
                ico: &'static str,
                lbl: &'static str,
                danger: bool,
                on_press: Box<dyn Fn(&mut OrbisApp)>,
                cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
        div()
            .id(SharedString::from(id))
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
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(p.text(12.6))
                    .text_color(tone)
                    .truncate()
                    .child(lbl),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.history_view.close_menus();
                on_press(this);
                cx.notify();
            }))
    };

    let card = div()
        .id(SharedString::from(format!("hist-row-pop-{entry_id}")))
        .absolute()
        .top(p.px(34.0))
        .right_0()
        .w(p.px(216.0))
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
            format!("hm-play-{entry_id}"),
            "play-fill",
            t(loc, "hero.play"),
            false,
            Box::new(move |a| a.play_from_history(entry_id)),
            cx,
        ))
        .child(item(
            format!("hm-q-{entry_id}"),
            "list-music",
            t(loc, "modal.add_to_queue"),
            false,
            Box::new(move |a| a.enqueue(&id_q)),
            cx,
        ))
        .child(item(
            format!("hm-like-{entry_id}"),
            if liked { "heart-fill" } else { "heart" },
            t(
                loc,
                if liked {
                    "modal.remove_favorite"
                } else {
                    "modal.add_favorite"
                },
            ),
            false,
            Box::new(move |a| a.toggle_like(&id_like)),
            cx,
        ))
        .child(item(
            format!("hm-pl-{entry_id}"),
            "plus",
            t(loc, "modal.add_to_playlist"),
            false,
            Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(id_pl.clone()))),
            cx,
        ))
        .child(item(
            format!("hm-alb-{entry_id}"),
            "disc-3",
            t(loc, "modal.view_album"),
            false,
            Box::new(move |a| {
                a.open_albums();
                a.selected_album = Some(alb_key.clone());
            }),
            cx,
        ))
        .child(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge))
        .child(item(
            format!("hm-rm-{entry_id}"),
            "trash-2",
            t(loc, "history.remove_entry"),
            true,
            Box::new(move |a| a.remove_history_entry(entry_id)),
            cx,
        ));
    deferred(card).with_priority(3).into_any_element()
}
