use super::super::state::PlaylistSort;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, deferred, div, px, rgb,
};
use orbis_types::{Playlist, Track};
pub(super) fn render_row_popover(
    app: &OrbisApp,
    pl: &Playlist,
    idx: usize,
    tr: &Track,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let can_reorder = app.playlist_view.sort == PlaylistSort::Custom
        && app.playlist_view.filter.trim().is_empty();
    let liked = app.session.liked.contains(&tr.id);
    let (k1, k_up, k_dn, k_rm) = (
        pl.key.clone(),
        pl.key.clone(),
        pl.key.clone(),
        pl.key.clone(),
    );
    let (t_play, t_next, t_q, t_lk, t_pl, alb_k) = (
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.cluster_key(),
    );

    let item = |id: String,
                ico: &'static str,
                lbl: &'static str,
                danger: bool,
                action: Box<dyn Fn(&mut OrbisApp)>,
                cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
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
            .child(icon_svg(
                ico,
                14.0 * p.m.zoom,
                if danger { rgb(0xf87171) } else { p.accent },
            ))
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
                this.playlist_view.close_menus();
                action(this);
                cx.notify();
            }))
            .into_any_element()
    };

    let mut items = vec![
        item(
            format!("prm-p-{idx}"),
            "play-fill",
            t(loc, "hero.play"),
            false,
            Box::new(move |a| a.play_playlist(&k1, Some(&t_play), false)),
            cx,
        ),
        item(
            format!("prm-n-{idx}"),
            "list-music",
            t(loc, "queue.play_next"),
            false,
            Box::new(move |a| a.play_track_next(&t_next)),
            cx,
        ),
        item(
            format!("prm-q-{idx}"),
            "plus",
            t(loc, "modal.add_to_queue"),
            false,
            Box::new(move |a| a.enqueue(&t_q)),
            cx,
        ),
    ];
    if can_reorder && idx > 0 {
        items.push(item(
            format!("prm-u-{idx}"),
            "arrow-up",
            t(loc, "queue.move_up"),
            false,
            Box::new(move |a| a.move_playlist_track(&k_up, idx, idx - 1)),
            cx,
        ));
    }
    if can_reorder && idx + 1 < pl.songs.len() {
        items.push(item(
            format!("prm-d-{idx}"),
            "arrow-down",
            t(loc, "queue.move_down"),
            false,
            Box::new(move |a| a.move_playlist_track(&k_dn, idx, idx + 1)),
            cx,
        ));
    }
    items.push(item(
        format!("prm-l-{idx}"),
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
        Box::new(move |a| a.toggle_like(&t_lk)),
        cx,
    ));
    items.push(item(
        format!("prm-pl-{idx}"),
        "plus",
        t(loc, "modal.add_to_playlist"),
        false,
        Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(t_pl.clone()))),
        cx,
    ));
    items.push(item(
        format!("prm-al-{idx}"),
        "disc-3",
        t(loc, "modal.view_album"),
        false,
        Box::new(move |a| {
            a.open_albums();
            a.selected_album = Some(alb_k.clone());
        }),
        cx,
    ));
    items.push(
        div()
            .h(p.px(1.0))
            .my(p.px(3.0))
            .bg(p.edge)
            .into_any_element(),
    );
    items.push(item(
        format!("prm-rm-{idx}"),
        "trash-2",
        t(loc, "playlist.remove_track"),
        true,
        Box::new(move |a| a.remove_track_from_playlist(&k_rm, idx)),
        cx,
    ));

    let card = div()
        .id(SharedString::from(format!("pl-row-pop-{idx}")))
        .absolute()
        .top(p.px(34.0))
        .right_0()
        .w(p.px(218.0))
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
        .children(items);
    deferred(card).with_priority(3).into_any_element()
}
