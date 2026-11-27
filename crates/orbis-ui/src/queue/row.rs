use super::logic::{PlayedMeta, format_relative_ago};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Rgba, SharedString, StatefulInteractiveElement, Styled, Window,
    deferred, div, prelude::*, px, rgb,
};
use orbis_types::{Track, format_clock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueRowRole {
    History,
    Current,
    Upcoming,
}

#[derive(Clone)]
pub struct DraggedQueueSlot {
    pub slot: usize,
    pub title: SharedString,
    pub artist: SharedString,
    pub p: Palette,
}

impl Render for DraggedQueueSlot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.0)).py(px(8.0)).rounded(px(10.0))
            .bg(self.p.modal).border_1().border_color(self.p.accent).shadow_lg()
            .flex().items_center().gap(px(8.0))
            .child(icon_svg("grip-vertical", 14.0, self.p.accent))
            .child(
                div().flex().flex_col()
                    .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(self.p.ink).child(self.title.clone()))
                    .child(div().text_size(px(11.0)).text_color(self.p.muted).child(self.artist.clone())),
            )
    }
}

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
        .w_full().px(px(10.0)).py(px(7.5)).rounded(px(7.0))
        .flex().items_center().gap(px(9.0)).cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 14.0, ico_tone))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(12.6)).text_color(tone).truncate().child(label.into()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_queue_row(
    app: &OrbisApp,
    tr: &Track,
    slot: usize,
    role: QueueRowRole,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let liked = app.session.liked.contains(&tr.id);
    let is_live = role == QueueRowRole::Current && app.audio.is_playing();
    let is_current = role == QueueRowRole::Current;
    let is_upcoming = role == QueueRowRole::Upcoming;
    let is_history = role == QueueRowRole::History;
    let menu_open = app.queue_ui.row_menu_slot == Some(slot);
    let total_len = app.session.queue.len();
    let can_up = is_upcoming && slot > app.session.slot + 1;
    let can_down = is_upcoming && slot + 1 < total_len;
    let tid_like = tr.id.clone();

    let status_line: Option<String> = if is_current {
        let pct = ((app.session.elapsed / tr.duration.max(0.1)) * 100.0).round().clamp(0.0, 100.0) as u8;
        let pct_s = pct.to_string();
        let key = if is_live { "queue.playing_pct" } else { "queue.paused_pct" };
        Some(tf(loc, key, &[("pct", &pct_s)]))
    } else if is_history {
        let text = match app.queue_ui.played_meta.get(&tr.id).copied() {
            Some(PlayedMeta { pct, at }) => {
                let pct_s = pct.to_string();
                let ago = format_relative_ago(at.elapsed());
                tf(loc, "queue.played_pct_ago", &[("pct", &pct_s), ("ago", &ago)])
            }
            None => t(loc, "queue.previously_played").into(),
        };
        Some(text)
    } else {
        None
    };

    let fmt_badge = if !tr.is_lossy && tr.bit_depth >= 16 {
        Some(format!("{} {}/{:.0}", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0))
    } else {
        None
    };

    let active_tint = Rgba { a: if app.session.color_mode.is_light() { 0.11 } else { 0.14 }, ..p.accent };
    let row_bg = if is_current { active_tint } else { Rgba { a: 0.0, ..p.card } };

    let mut row = div()
        .id(SharedString::from(format!("queue-row-{slot}")))
        .relative()
        .w_full()
        .min_h(px(if is_current { 74.0 } else { 62.0 }))
        .px(px(14.0))
        .py(px(if is_current { 11.0 } else { 8.0 }))
        .rounded(px(10.0))
        .bg(row_bg)
        .when(is_current, |el| el.border_1().border_color(Rgba { a: 0.25, ..p.accent }))
        .when(!is_current, |el| el.border_b_1().border_color(p.row_border).hover(|s| s.bg(p.active_glass)))
        .when(is_history, |el| el.opacity(0.74))
        .flex()
        .items_center()
        .gap(px(12.0));

    if is_upcoming {
        let drag_val = DraggedQueueSlot {
            slot,
            title: SharedString::from(tr.title.clone()),
            artist: SharedString::from(tr.artist.clone()),
            p,
        };
        row = row
            .on_drag(drag_val, |d, _, _, cx| cx.new(|_| d.clone()))
            .drag_over::<DraggedQueueSlot>(move |style, dragged, _, _| {
                if dragged.slot == slot {
                    style
                } else {
                    style.bg(p.active_glass).border_t_2().border_color(p.accent)
                }
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedQueueSlot, _, cx| {
                this.move_queue_slot(dragged.slot, slot);
                cx.notify();
            }));
    }

    row = row
        // Left indicator (Roon's accent indicator bar on current track, or subtle index on upcoming)
        .child(
            div()
                .w(px(18.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(is_current, |el| {
                    el.child(div().w(px(11.0)).h(px(3.5)).rounded(px(999.0)).bg(p.accent))
                })
                .when(is_upcoming, |el| {
                    let pos = slot.saturating_sub(app.session.slot);
                    el.child(div().text_size(px(11.0)).text_color(p.muted).child(pos.to_string()))
                })
                .when(is_history, |el| {
                    el.child(div().size(px(5.0)).rounded(px(999.0)).bg(p.edge))
                }),
        )
        // Main clickable track body (cover + title/artist + live status line)
        .child(
            div()
                .id(SharedString::from(format!("q-main-{slot}")))
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(13.0))
                .cursor_pointer()
                .child(
                    div()
                        .size(px(if is_current { 48.0 } else { 42.0 }))
                        .rounded(px(7.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 22.0, 7.0)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .text_size(px(14.0))
                                        .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                        .text_color(if is_live { p.accent } else { p.ink })
                                        .truncate()
                                        .child(tr.title.clone()),
                                )
                                .when_some(fmt_badge, |el, badge| {
                                    el.child(
                                        div()
                                            .px(px(6.0)).py(px(1.5)).rounded(px(5.0)).flex_shrink_0()
                                            .bg(p.badge_bg).border_1().border_color(p.badge_border)
                                            .text_size(px(9.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent)
                                            .child(badge),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.2))
                                .text_color(p.subtle)
                                .truncate()
                                .child(format!("{} · {}", tr.artist, tr.album)),
                        )
                        .when_some(status_line, |el, line| {
                            el.child(
                                div()
                                    .mt(px(2.0)).flex().items_center().gap(px(6.0))
                                    .child(
                                        div()
                                            .size(px(16.0)).rounded(px(999.0)).bg(p.accent).flex_shrink_0()
                                            .flex().items_center().justify_center()
                                            .text_size(px(9.2)).font_weight(FontWeight::BOLD).text_color(p.primary_ink)
                                            .child("H"),
                                    )
                                    .child(div().text_size(px(11.4)).text_color(p.muted).truncate().child(line)),
                            )
                        }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_queue_slot(slot);
                    cx.notify();
                })),
        )
        // Right side controls: duration, favorite heart, overflow menu, drag handle
        .child(div().w(px(44.0)).text_size(px(12.2)).text_color(p.muted).flex_shrink_0().child(format_clock(tr.duration)))
        .child(
            div()
                .id(SharedString::from(format!("q-like-{slot}")))
                .size(px(30.0)).rounded(px(999.0)).flex_shrink_0()
                .flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0, if liked { p.accent } else { p.subtle }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&tid_like);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("q-opt-{slot}")))
                .size(px(30.0)).rounded(px(999.0)).flex_shrink_0()
                .flex().items_center().justify_center().cursor_pointer()
                .when(menu_open, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("ellipsis", 15.5, if menu_open { p.accent } else { p.subtle }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.queue_ui.header_menu_open = false;
                    this.queue_ui.radio_menu_open = false;
                    this.queue_ui.row_menu_slot = if this.queue_ui.row_menu_slot == Some(slot) { None } else { Some(slot) };
                    cx.notify();
                })),
        )
        .child(
            div()
                .w(px(26.0)).h(px(30.0)).rounded(px(6.0)).flex_shrink_0()
                .flex().items_center().justify_center()
                .when(is_upcoming, |el| el.cursor(CursorStyle::OpenHand).hover(|s| s.bg(p.active_glass)))
                .when(!is_upcoming, |el| el.opacity(0.32))
                .child(icon_svg("grip-vertical", 15.0, if is_upcoming { p.accent } else { p.muted })),
        );

    if menu_open {
        let tid_pl = tr.id.clone();
        let tid_alb = tr.id.clone();
        let tid_rad = tr.id.clone();
        let tid_end = tr.id.clone();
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
        items.push(div().h(px(1.0)).my(px(3.0)).bg(p.edge).into_any_element());
        items.push(queue_menu_item(format!("qm-rm-{slot}"), "trash-2", t(loc, "queue.remove_track"), true, p, move |this, _| this.remove_queue_slot(slot), cx));

        let popover = div()
            .id(SharedString::from(format!("q-row-pop-{slot}")))
            .absolute().top(px(54.0)).right(px(36.0)).w(px(216.0)).p(px(6.0))
            .rounded(px(12.0)).bg(p.modal).border_1().border_color(p.edge).shadow_lg()
            .flex().flex_col().gap(px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(items);
        row = row.child(deferred(popover).with_priority(2));
    }

    row.into_any_element()
}
