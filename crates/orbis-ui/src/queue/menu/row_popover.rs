use super::super::row::QueueRowRole;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    Styled, deferred, div,
};

use super::queue_menu_item;

pub(crate) fn render_row_popover(
    app: &OrbisApp,
    track_id: &str,
    slot: usize,
    role: QueueRowRole,
    is_live: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let is_current = role == QueueRowRole::Current;
    let is_upcoming = role == QueueRowRole::Upcoming;
    let is_history = role == QueueRowRole::History;
    let can_up = is_upcoming && slot > app.session.slot + 1;
    let can_down = is_upcoming && slot + 1 < app.session.queue.len();

    let (tid_pl, tid_alb, tid_rad, tid_end) = (
        track_id.to_string(),
        track_id.to_string(),
        track_id.to_string(),
        track_id.to_string(),
    );

    let mut items: Vec<AnyElement> = vec![queue_menu_item(
        format!("qm-play-{slot}"),
        if is_live { "pause-fill" } else { "play-fill" },
        t(
            loc,
            if is_live {
                "hero.pause"
            } else {
                "queue.play_now"
            },
        ),
        false,
        p,
        move |this, _| this.jump_to_queue_slot(slot),
        cx,
    )];
    if !is_current && slot != app.session.slot + 1 {
        items.push(queue_menu_item(
            format!("qm-next-{slot}"),
            "list-music",
            t(loc, "queue.play_next"),
            false,
            p,
            move |this, _| this.play_slot_next(slot),
            cx,
        ));
    }
    if can_up {
        items.push(queue_menu_item(
            format!("qm-up-{slot}"),
            "arrow-up",
            t(loc, "queue.move_up"),
            false,
            p,
            move |this, _| this.move_queue_slot(slot, slot - 1),
            cx,
        ));
    }
    if can_down {
        items.push(queue_menu_item(
            format!("qm-dn-{slot}"),
            "arrow-down",
            t(loc, "queue.move_down"),
            false,
            p,
            move |this, _| this.move_queue_slot(slot, slot + 1),
            cx,
        ));
    }
    if is_history {
        items.push(queue_menu_item(
            format!("qm-end-{slot}"),
            "plus",
            t(loc, "modal.add_to_queue"),
            false,
            p,
            move |this, _| {
                this.queue_ui.close_menus();
                this.enqueue(&tid_end);
            },
            cx,
        ));
    }
    items.push(queue_menu_item(
        format!("qm-rad-{slot}"),
        "radio",
        t(loc, "queue.start_radio_track"),
        false,
        p,
        move |this, _| {
            this.queue_ui.close_menus();
            this.start_orbit_radio_from(&tid_rad);
        },
        cx,
    ));
    items.push(queue_menu_item(
        format!("qm-pl-{slot}"),
        "plus",
        t(loc, "modal.add_to_playlist"),
        false,
        p,
        move |this, _| {
            this.queue_ui.close_menus();
            this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone()));
        },
        cx,
    ));
    items.push(queue_menu_item(
        format!("qm-alb-{slot}"),
        "disc-3",
        t(loc, "modal.view_album"),
        false,
        p,
        move |this, _| {
            this.queue_ui.close_menus();
            this.modal = Some(ModalKind::AlbumDetail(tid_alb.clone()));
        },
        cx,
    ));
    items.push(
        div()
            .h(p.px(1.0))
            .my(p.px(3.0))
            .bg(p.edge)
            .into_any_element(),
    );
    items.push(queue_menu_item(
        format!("qm-rm-{slot}"),
        "trash-2",
        t(loc, "queue.remove_track"),
        true,
        p,
        move |this, _| this.remove_queue_slot(slot),
        cx,
    ));

    let pop = div()
        .id(SharedString::from(format!("q-row-pop-{slot}")))
        .absolute()
        .top(p.px(54.0))
        .right(p.px(36.0))
        .w(p.px(220.0))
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
    deferred(pop).with_priority(2).into_any_element()
}
