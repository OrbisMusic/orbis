use super::row::QueueRowRole;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::popover_menu::{anchored_menu, menu_card, menu_item, menu_sep};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(crate) fn toolbar_icon_btn(
    id: &'static str,
    ico: &'static str,
    tip: &'static str,
    active: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .icon_tip(tip, p)
        .size(p.px(32.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 15.5 * p.m.zoom, if active { p.accent } else { p.subtle }))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            this.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
        }))
        .into_any_element()
}

pub(crate) fn render_header_popover(app: &OrbisApp, history_count: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mut items: Vec<AnyElement> = vec![
        menu_item("qh-save-pl", "plus", t(loc, "queue.save_playlist"), false, p, |this, _| this.save_queue_as_playlist(), cx),
        menu_item("qh-play-top", "play-fill", t(loc, "queue.play_from_start"), false, p, |this, _| this.jump_to_queue_slot(0), cx),
        menu_item("qh-dedupe", "list-music", t(loc, "queue.remove_dupes"), false, p, |this, _| this.dedupe_queue_upcoming(), cx),
    ];
    if history_count > 0 {
        items.push(menu_item("qh-clr-hist", "x", t(loc, "queue.clear_history"), false, p, |this, _| this.clear_queue_history(), cx));
    }
    items.push(menu_sep(p));
    items.push(menu_item("qh-clr-all", "trash-2", t(loc, "queue.clear_all"), true, p, |this, _| this.clear_all_queue(), cx));

    anchored_menu(32.0, menu_card("q-header-popover", p, cx).children(items), p)
}

pub(crate) fn render_row_popover(
    app: &OrbisApp,
    track_id: &str,
    slot: usize,
    role: QueueRowRole,
    is_live: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let is_current = role == QueueRowRole::Current;
    let is_upcoming = role == QueueRowRole::Upcoming;
    let is_history = role == QueueRowRole::History;
    let can_up = is_upcoming && slot as u64 > app.queue.slot + 1;
    let can_down = is_upcoming && (slot as u64) + 1 < app.queue.len;

    let uid = format!("{slot}-{track_id}");
    let (tid_play, tid_next, tid_up, tid_dn, tid_rm) =
        (track_id.to_string(), track_id.to_string(), track_id.to_string(), track_id.to_string(), track_id.to_string());
    let (tid_pl, tid_alb, tid_rad, tid_end) = (track_id.to_string(), track_id.to_string(), track_id.to_string(), track_id.to_string());

    let mut items: Vec<AnyElement> = vec![menu_item(
        format!("qm-play-{uid}"),
        if is_live { "pause-fill" } else { "play-fill" },
        t(loc, if is_live { "hero.pause" } else { "queue.play_now" }),
        false,
        p,
        move |this, _| this.jump_to_queue_row(slot, tid_play.clone()),
        cx,
    )];
    if !is_current && slot as u64 != app.queue.slot + 1 {
        items.push(menu_item(
            format!("qm-next-{uid}"),
            "list-music",
            t(loc, "queue.play_next"),
            false,
            p,
            move |this, _| this.play_slot_next(slot, tid_next.clone()),
            cx,
        ));
    }
    if can_up {
        items.push(menu_item(
            format!("qm-up-{uid}"),
            "arrow-up",
            t(loc, "queue.move_up"),
            false,
            p,
            move |this, _| this.move_queue_slot(slot, slot - 1, tid_up.clone()),
            cx,
        ));
    }
    if can_down {
        items.push(menu_item(
            format!("qm-dn-{uid}"),
            "arrow-down",
            t(loc, "queue.move_down"),
            false,
            p,
            move |this, _| this.move_queue_slot(slot, slot + 1, tid_dn.clone()),
            cx,
        ));
    }
    if is_history {
        items.push(menu_item(
            format!("qm-end-{uid}"),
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
    items.push(menu_item(
        format!("qm-rad-{uid}"),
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
    items.push(menu_item(
        format!("qm-pl-{uid}"),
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
    items.push(menu_item(
        format!("qm-alb-{uid}"),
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
    items.push(menu_sep(p));
    items.push(menu_item(
        format!("qm-rm-{uid}"),
        "trash-2",
        t(loc, "queue.remove_track"),
        true,
        p,
        move |this, _| this.remove_queue_slot(slot, tid_rm.clone()),
        cx,
    ));

    anchored_menu(30.0, menu_card(format!("q-row-pop-{uid}"), p, cx).children(items), p)
}
