use super::logic::{PlayedMeta, format_relative_ago};
use super::menu::render_row_popover;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::popover_menu::menu_btn;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::bind_row_hover;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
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
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(10.0))
            .bg(self.p.modal)
            .border_1()
            .border_color(self.p.accent)
            .shadow_lg()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(icon_svg("grip-vertical", 14.0, self.p.accent))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(self.p.ink).child(self.title.clone()))
                    .child(div().text_size(px(11.0)).text_color(self.p.muted).child(self.artist.clone())),
            )
    }
}

pub fn render_queue_row(app: &OrbisApp, tr: &Track, slot: usize, role: QueueRowRole, liked: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let is_current = role == QueueRowRole::Current;
    let is_upcoming = role == QueueRowRole::Upcoming;
    let is_history = role == QueueRowRole::History;
    let is_live = is_current && app.is_playing();
    let menu_open = app.queue_ui.row_menu_slot == Some(slot);
    let tid_like = tr.id.clone();

    let status_line: Option<String> = if is_current {
        let pct = ((app.session.elapsed / tr.duration.max(0.1)) * 100.0).round().clamp(0.0, 100.0) as u8;
        let pct_s = pct.to_string();
        Some(tf(loc, if is_live { "queue.playing_pct" } else { "queue.paused_pct" }, &[("pct", &pct_s)]))
    } else if is_history {
        Some(match app.queue_ui.played_meta.get(&tr.id).copied() {
            Some(PlayedMeta { pct, at }) => {
                let (pct_s, ago) = (pct.to_string(), format_relative_ago(at.elapsed(), loc));
                tf(loc, "queue.played_pct_ago", &[("pct", &pct_s), ("ago", &ago)])
            }
            None => t(loc, "queue.previously_played").into(),
        })
    } else {
        None
    };

    let fmt_badge = (!tr.is_lossy && tr.bit_depth >= 16).then(|| format!("{} {}/{:.0}", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0));
    // Same flat full-width rows as History: tinted when current, accent hover, bottom rule only.
    let row_bg = if is_current { Rgba { a: 0.13, ..p.accent } } else { Rgba { a: 0.0, ..p.card } };
    let hover_bg = Rgba { a: 0.08, ..p.accent };

    let row_key = format!("queue-row-{slot}");
    let mut row = div()
        .id(SharedString::from(row_key.clone()))
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .relative()
        .w_full()
        .min_h(p.px(if is_current { 74.0 } else { 62.0 }))
        .px(p.px(14.0))
        .py(p.px(if is_current { 11.0 } else { 8.0 }))
        .bg(row_bg)
        .border_b(p.bw())
        .border_color(p.row_border)
        .when(!is_current, |el| el.hover(move |s| s.bg(hover_bg)))
        .when(is_history, |el| el.opacity(0.74))
        .flex()
        .items_center()
        .gap(p.px(12.0));

    // Upcoming rows: the number turns into the drag grip on hover (not mid-drag), as in playlists.
    let show_grip = app.hovered_track_row.as_deref() == Some(row_key.as_str()) && !cx.has_active_drag();
    let mut idx_cell = div()
        .id(SharedString::from(format!("q-idx-{slot}")))
        .w(p.px(26.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .when(is_current, |el| el.child(div().w(p.px(11.0)).h(p.px(3.5)).rounded(p.r(999.0)).bg(p.accent)))
        .when(is_upcoming, |el| {
            el.child(if show_grip {
                div().size(p.px(26.0)).rounded(p.r(7.0)).flex().items_center().justify_center().hover(|s| s.bg(p.active_glass)).child(icon_svg(
                    "grip-vertical",
                    15.0 * p.m.zoom,
                    p.subtle,
                ))
            } else {
                div().text_size(p.text(11.0)).text_color(p.muted).child((slot as u64).saturating_sub(app.queue.slot).to_string())
            })
        })
        .when(is_history, |el| el.child(div().size(p.px(5.0)).rounded(p.r(999.0)).bg(p.edge)));

    if is_upcoming {
        let drag_val = DraggedQueueSlot { slot, title: SharedString::from(tr.title.clone()), artist: SharedString::from(tr.artist.clone()), p };
        idx_cell = idx_cell.cursor(CursorStyle::OpenHand).on_drag(drag_val, |d, _, _, cx| cx.new(|_| d.clone()));
        row = row
            .drag_over::<DraggedQueueSlot>(
                move |style, dragged, _, _| {
                    if dragged.slot == slot { style } else { style.bg(p.active_glass).border_t_2().border_color(p.accent) }
                },
            )
            .on_drop(cx.listener(move |this, dragged: &DraggedQueueSlot, _, cx| {
                this.move_queue_slot(dragged.slot, slot);
                cx.notify();
            }));
    }

    row = row
        .child(idx_cell)
        .child(
            div()
                .id(SharedString::from(format!("q-main-{slot}")))
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(13.0))
                .cursor_pointer()
                .child(
                    div()
                        .size(p.px(if is_current { 48.0 } else { 42.0 }))
                        .rounded(p.r(7.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .child(render_track_cover(tr, p.r(7.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(
                                    div()
                                        .min_w(p.px(0.0))
                                        .text_size(p.text(14.0))
                                        .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                        .text_color(if is_live { p.accent } else { p.ink })
                                        .truncate()
                                        .child(tr.title.clone()),
                                )
                                .when_some(fmt_badge, |el, badge| {
                                    el.child(
                                        div()
                                            .px(p.px(6.0))
                                            .py(p.px(1.5))
                                            .rounded(p.r(5.0))
                                            .flex_shrink_0()
                                            .bg(p.badge_bg)
                                            .border(p.bw())
                                            .border_color(p.badge_border)
                                            .text_size(p.text(9.6))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.accent)
                                            .child(badge),
                                    )
                                }),
                        )
                        .child(div().text_size(p.text(12.2)).text_color(p.subtle).truncate().child(format!("{} · {}", tr.artist, tr.album)))
                        .when_some(status_line, |el, line| {
                            el.child(
                                div()
                                    .mt(p.px(2.0))
                                    .flex()
                                    .items_center()
                                    .gap(p.px(6.0))
                                    .child(
                                        div()
                                            .size(p.px(16.0))
                                            .rounded(p.r(999.0))
                                            .bg(p.accent)
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(p.text(9.2))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.primary_ink)
                                            .child("H"),
                                    )
                                    .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(line)),
                            )
                        }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.jump_to_queue_slot(slot);
                    cx.notify();
                })),
        )
        .child(div().w(p.px(44.0)).text_size(p.text(12.2)).text_color(p.muted).flex_shrink_0().child(format_clock(tr.duration)))
        .child(
            div()
                .id(SharedString::from(format!("q-like-{slot}")))
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&tid_like);
                    cx.notify();
                })),
        )
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .child(
                    menu_btn(format!("q-opt-{slot}"), 30.0, false, menu_open, p, cx, move |this| {
                        this.queue_ui.close_menus();
                        this.queue_ui.row_menu_slot = Some(slot);
                    })
                    .icon_tip(t(loc, "tip.more"), p),
                )
                .when(menu_open, |el| el.child(render_row_popover(app, &tr.id, slot, role, is_live, p, cx))),
        );

    row.into_any_element()
}
