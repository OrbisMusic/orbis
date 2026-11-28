use super::row::QueueRowRole;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, rgb,
};

pub(crate) fn queue_menu_item(
    id: impl Into<SharedString>,
    ico: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let tone = if danger { rgb(0xf87171) } else { p.ink };
    let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
    div()
        .id(id.into())
        .w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
        .flex().items_center().gap(p.px(9.0)).cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(tone).truncate().child(label.into()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub(crate) fn toolbar_icon_btn(
    id: &'static str,
    ico: &'static str,
    active: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .size(p.px(32.0)).rounded(p.r(999.0))
        .flex().items_center().justify_center().cursor_pointer()
        .when(active, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 15.5 * p.m.zoom, if active { p.accent } else { p.subtle }))
        .on_click(cx.listener(move |this, _, _, cx| { on_press(this); cx.notify(); }))
        .into_any_element()
}

pub(crate) fn render_header_popover(
    app: &OrbisApp,
    history_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let mut items: Vec<AnyElement> = vec![
        queue_menu_item("qh-save-pl", "plus", t(loc, "queue.save_playlist"), false, p, |this, _| this.save_queue_as_playlist(), cx),
        queue_menu_item("qh-play-top", "play-fill", t(loc, "queue.play_from_start"), false, p, |this, _| this.jump_to_queue_slot(0), cx),
        queue_menu_item("qh-dedupe", "list-music", t(loc, "queue.remove_dupes"), false, p, |this, _| this.dedupe_queue_upcoming(), cx),
    ];
    if history_count > 0 {
        items.push(queue_menu_item("qh-clr-hist", "x", t(loc, "queue.clear_history"), false, p, |this, _| this.clear_queue_history(), cx));
    }
    items.push(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element());
    items.push(queue_menu_item("qh-clr-all", "trash-2", t(loc, "queue.clear_all"), true, p, |this, _| this.clear_all_queue(), cx));

    let pop = div()
        .id("q-header-popover")
        .absolute().top(p.px(54.0)).right_0().w(p.px(224.0)).p(p.px(6.0))
        .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items);
    deferred(pop).with_priority(3).into_any_element()
}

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
        t(loc, if is_live { "hero.pause" } else { "queue.play_now" }),
        false,
        p,
        move |this, _| this.jump_to_queue_slot(slot),
        cx,
    )];
    if !is_current && slot != app.session.slot + 1 {
        items.push(queue_menu_item(format!("qm-next-{slot}"), "list-music", t(loc, "queue.play_next"), false, p, move |this, _| this.play_slot_next(slot), cx));
    }
    if can_up {
        items.push(queue_menu_item(format!("qm-up-{slot}"), "arrow-up", t(loc, "queue.move_up"), false, p, move |this, _| this.move_queue_slot(slot, slot - 1), cx));
    }
    if can_down {
        items.push(queue_menu_item(format!("qm-dn-{slot}"), "arrow-down", t(loc, "queue.move_down"), false, p, move |this, _| this.move_queue_slot(slot, slot + 1), cx));
    }
    if is_history {
        items.push(queue_menu_item(format!("qm-end-{slot}"), "plus", t(loc, "modal.add_to_queue"), false, p, move |this, _| { this.queue_ui.close_menus(); this.enqueue(&tid_end); }, cx));
    }
    items.push(queue_menu_item(format!("qm-rad-{slot}"), "radio", t(loc, "queue.start_radio_track"), false, p, move |this, _| { this.queue_ui.close_menus(); this.start_orbit_radio_from(&tid_rad); }, cx));
    items.push(queue_menu_item(format!("qm-pl-{slot}"), "plus", t(loc, "modal.add_to_playlist"), false, p, move |this, _| { this.queue_ui.close_menus(); this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone())); }, cx));
    items.push(queue_menu_item(format!("qm-alb-{slot}"), "disc-3", t(loc, "modal.view_album"), false, p, move |this, _| { this.queue_ui.close_menus(); this.modal = Some(ModalKind::AlbumDetail(tid_alb.clone())); }, cx));
    items.push(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element());
    items.push(queue_menu_item(format!("qm-rm-{slot}"), "trash-2", t(loc, "queue.remove_track"), true, p, move |this, _| this.remove_queue_slot(slot), cx));

    let pop = div()
        .id(SharedString::from(format!("q-row-pop-{slot}")))
        .absolute().top(p.px(54.0)).right(p.px(36.0)).w(p.px(220.0)).p(p.px(6.0))
        .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
        .flex().flex_col().gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items);
    deferred(pop).with_priority(2).into_any_element()
}
