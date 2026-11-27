mod logic;
mod ops;
mod row;

pub use logic::QueueUiState;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, deferred, div, prelude::*, px,
};
use logic::{format_remaining_duration, pick_orbit_radio_tracks, remaining_summary};
use orbis_types::RepeatMode;
use row::{QueueRowRole, queue_menu_item, render_queue_row};

pub fn render_queue_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let queue_len = app.session.queue.len();
    let slot = app.session.slot.min(queue_len.saturating_sub(1));
    let (rem_count, rem_secs) = remaining_summary(&app.tracks, &app.session.queue, slot, app.session.elapsed);
    let history_count = if queue_len == 0 { 0 } else { slot };
    let upcoming_count = queue_len.saturating_sub(slot + 1);

    let summary_text = if rem_count == 0 {
        t(loc, "queue.empty_summary").to_string()
    } else {
        let n = rem_count.to_string();
        let dur = format_remaining_duration(rem_secs);
        let key = if rem_count == 1 { "queue.remaining_one" } else { "queue.remaining_many" };
        tf(loc, key, &[("n", &n), ("dur", &dur)])
    };

    let mut history_rows: Vec<AnyElement> = Vec::new();
    if app.queue_ui.show_history && history_count > 0 {
        for idx in 0..history_count {
            if let Some(tr) = app.track_by_id(&app.session.queue[idx]) {
                history_rows.push(render_queue_row(app, tr, idx, QueueRowRole::History, p, cx));
            }
        }
    }

    let mut active_and_upcoming: Vec<AnyElement> = Vec::new();
    if queue_len > 0 {
        if let Some(cur) = app.track_by_id(&app.session.queue[slot]) {
            active_and_upcoming.push(render_queue_row(app, cur, slot, QueueRowRole::Current, p, cx));
        }
        for idx in (slot + 1)..queue_len {
            if let Some(tr) = app.track_by_id(&app.session.queue[idx]) {
                active_and_upcoming.push(render_queue_row(app, tr, idx, QueueRowRole::Upcoming, p, cx));
            }
        }
    }

    let seed = app.current_track();
    let radio_ready = pick_orbit_radio_tracks(&app.tracks, &app.session.queue, seed.map(|t| t.id.as_str()), 8).len();
    let radio_hint = if app.session.orbit_radio && radio_ready > 0 {
        let n = radio_ready.to_string();
        let genre = seed.map(|t| t.genre.as_str()).filter(|g| !g.is_empty()).unwrap_or("Library");
        Some(tf(loc, "queue.radio_seed_hint", &[("genre", genre), ("n", &n)]))
    } else {
        None
    };

    let header = render_header(app, &summary_text, history_count, upcoming_count, p, cx);
    let divider = render_section_divider(app, history_count, p, cx);
    let footer = render_orbit_radio_footer(app, radio_ready, radio_hint, p, cx);

    div()
        .id("queue-page-root")
        .w_full().min_h_full().flex().flex_col()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            if this.queue_ui.has_open_menu() {
                this.queue_ui.close_menus();
                cx.notify();
            }
        }))
        .child(header)
        .when(!history_rows.is_empty(), |el| {
            el.child(
                div().mb(px(14.0)).flex().flex_col().gap(px(4.0))
                    .child(
                        div().mb(px(6.0)).flex().items_center().gap(px(10.0))
                            .child(div().text_size(px(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "queue.previously_played")))
                            .child(div().flex_1().h(px(1.0)).bg(p.edge)),
                    )
                    .children(history_rows),
            )
        })
        .child(divider)
        .child(
            div()
                .flex_1().min_h(px(220.0)).pt(px(8.0)).pb(px(28.0)).flex().flex_col().gap(px(4.0))
                .when(active_and_upcoming.is_empty(), |el| el.child(render_empty_state(app, p, cx)))
                .children(active_and_upcoming),
        )
        .child(footer)
        .into_any_element()
}

fn render_header(
    app: &OrbisApp,
    summary_text: &str,
    history_count: usize,
    upcoming_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let repeat_on = app.session.repeat != RepeatMode::Off;
    let shuffle_on = app.session.shuffle;
    let menu_open = app.queue_ui.header_menu_open;
    let has_undo = app.queue_ui.undo.is_some();

    let mut bar = div()
        .relative()
        .mt(px(42.0)).min_h(px(58.0)).pt(px(8.0)).mb(px(14.0))
        .pb(px(14.0)).border_b_1().border_color(p.row_border)
        .flex().items_center().justify_between().gap(px(16.0))
        .child(
            div().flex().items_baseline().gap(px(14.0))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.queue")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(div().text_size(px(13.6)).text_color(p.subtle).child(summary_text.to_string())),
        )
        .child(
            div().flex().items_center().gap(px(6.0))
                .when(has_undo, |el| {
                    el.child(
                        div()
                            .id("q-btn-undo")
                            .h(px(30.0)).px(px(10.0)).rounded(px(999.0))
                            .bg(p.badge_bg).border_1().border_color(p.badge_border)
                            .flex().items_center().gap(px(5.0)).cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .child(icon_svg("undo-2", 13.0, p.accent))
                            .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "queue.undo")))
                            .on_click(cx.listener(|this, _, _, cx| { this.undo_queue_change(); cx.notify(); })),
                    )
                })
                .child(
                    div()
                        .id("q-btn-clear-up")
                        .h(px(30.0)).px(px(11.0)).rounded(px(8.0))
                        .flex().items_center().gap(px(6.0))
                        .when(upcoming_count > 0, |el| el.cursor_pointer().hover(|s| s.bg(p.active_glass)))
                        .when(upcoming_count == 0, |el| el.opacity(0.42))
                        .child(icon_svg("x", 13.5, p.subtle))
                        .child(div().text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "queue.clear_upcoming")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if upcoming_count > 0 { this.clear_upcoming(); cx.notify(); }
                        })),
                )
                .child(toolbar_icon_btn(
                    "q-btn-repeat",
                    if app.session.repeat == RepeatMode::One { "repeat-1" } else { "repeat" },
                    repeat_on,
                    p,
                    |this| {
                        this.session.repeat = this.session.repeat.next();
                        let lbl = this.session.repeat.label();
                        this.persist();
                        this.notify_toast(lbl);
                    },
                    cx,
                ))
                .child(toolbar_icon_btn("q-btn-shuffle", "shuffle", shuffle_on, p, OrbisApp::toggle_shuffle, cx))
                .child(
                    div()
                        .id("q-btn-more")
                        .size(px(32.0)).rounded(px(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .when(menu_open, |el| el.bg(p.active_glass))
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("ellipsis", 16.0, if menu_open { p.accent } else { p.subtle }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_ui.row_menu_slot = None;
                            this.queue_ui.radio_menu_open = false;
                            this.queue_ui.header_menu_open = !this.queue_ui.header_menu_open;
                            cx.notify();
                        })),
                ),
        );

    if menu_open {
        let mut items: Vec<AnyElement> = vec![
            queue_menu_item("qh-save-pl", "plus", t(loc, "queue.save_playlist"), false, p, |this, _| this.save_queue_as_playlist(), cx),
            queue_menu_item("qh-play-top", "play-fill", t(loc, "queue.play_from_start"), false, p, |this, _| this.jump_to_queue_slot(0), cx),
            queue_menu_item("qh-dedupe", "list-music", t(loc, "queue.remove_dupes"), false, p, |this, _| this.dedupe_queue_upcoming(), cx),
        ];
        if history_count > 0 {
            items.push(queue_menu_item("qh-clr-hist", "x", t(loc, "queue.clear_history"), false, p, |this, _| this.clear_queue_history(), cx));
        }
        items.push(div().h(px(1.0)).my(px(3.0)).bg(p.edge).into_any_element());
        items.push(queue_menu_item("qh-clr-all", "trash-2", t(loc, "queue.clear_all"), true, p, |this, _| this.clear_all_queue(), cx));
        let pop = div()
            .id("q-header-popover")
            .absolute().top(px(54.0)).right_0().w(px(224.0)).p(px(6.0))
            .rounded(px(12.0)).bg(p.modal).border_1().border_color(p.edge).shadow_lg()
            .flex().flex_col().gap(px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(items);
        bar = bar.child(deferred(pop).with_priority(3));
    }
    bar.into_any_element()
}

fn render_section_divider(app: &OrbisApp, history_count: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let right_label: SharedString = if history_count == 0 {
        t(loc, "queue.no_history").into()
    } else if app.queue_ui.show_history {
        t(loc, "queue.hide_history").into()
    } else {
        let n = history_count.to_string();
        tf(loc, "queue.show_history", &[("n", &n)]).into()
    };

    div()
        .mb(px(8.0)).flex().items_center().gap(px(12.0))
        .child(div().text_size(px(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "queue.upcoming")))
        .child(div().flex_1().h(px(1.0)).bg(p.edge))
        .child(
            div()
                .id("q-toggle-history")
                .px(px(8.0)).py(px(3.0)).rounded(px(6.0))
                .text_size(px(11.6))
                .text_color(if history_count > 0 { p.subtle } else { p.muted })
                .when(history_count > 0, |el| el.cursor_pointer().hover(|s| s.bg(p.active_glass).text_color(p.ink)))
                .child(right_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if history_count > 0 {
                        this.queue_ui.show_history = !this.queue_ui.show_history;
                        cx.notify();
                    }
                })),
        )
        .into_any_element()
}

fn render_empty_state(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .py(px(48.0)).flex().flex_col().items_center().justify_center().gap(px(12.0))
        .child(icon_svg("list-music", 32.0, p.muted))
        .child(div().text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "queue.empty_title")))
        .child(div().text_size(px(13.0)).text_color(p.muted).child(t(loc, "queue.empty_desc")))
        .child(
            div().mt(px(6.0)).flex().items_center().gap(px(10.0))
                .child(
                    div()
                        .id("q-empty-play-all")
                        .h(px(36.0)).px(px(16.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                        .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                        .child(icon_svg("play-fill", 13.5, p.primary_ink))
                        .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "queue.play_library")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let all: Vec<String> = this.tracks.iter().map(|t| t.id.clone()).collect();
                            this.start_queue(all, 0, "Your Shelf", None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("q-empty-radio")
                        .h(px(36.0)).px(px(16.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                        .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("radio", 14.0, p.accent))
                        .child(div().text_size(px(12.8)).text_color(p.ink).child(t(loc, "queue.start_radio")))
                        .on_click(cx.listener(|this, _, _, cx| { this.queue_orbit_radio_batch(8); cx.notify(); })),
                ),
        )
        .into_any_element()
}

fn render_orbit_radio_footer(
    app: &OrbisApp,
    radio_ready: usize,
    radio_hint: Option<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let on = app.session.orbit_radio;
    let menu_open = app.queue_ui.radio_menu_open;
    let mut footer = div()
        .relative()
        .w_full().pt(px(20.0)).pb(px(28.0)).border_t_1().border_color(p.edge)
        .flex().items_center().justify_between().gap(px(16.0))
        .child(
            div().flex().flex_col().gap(px(6.0))
                .child(div().text_size(px(21.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "queue.radio_title")))
                .child(
                    div().flex().items_center().gap(px(12.0))
                        .child(div().text_size(px(12.8)).text_color(p.subtle).child(t(loc, "queue.radio_desc")))
                        .child(
                            div()
                                .id("q-radio-toggle")
                                .flex().items_center().gap(px(7.0)).cursor_pointer()
                                .child(
                                    div()
                                        .w(px(36.0)).h(px(20.0)).p(px(2.5)).rounded(px(999.0))
                                        .bg(if on { p.accent } else { p.edge })
                                        .flex().items_center().when(on, |el| el.justify_end())
                                        .child(div().size(px(15.0)).rounded(px(999.0)).bg(if on { p.primary_ink } else { p.subtle })),
                                )
                                .child(div().text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(if on { p.ink } else { p.muted }).child(t(loc, if on { "queue.yes" } else { "queue.no" })))
                                .on_click(cx.listener(|this, _, _, cx| { this.toggle_orbit_radio(); cx.notify(); })),
                        )
                        .when_some(radio_hint, |el, hint| {
                            el.child(div().text_size(px(11.8)).text_color(p.muted).child(format!("· {hint}")))
                        }),
                ),
        )
        .child(
            div().flex().items_center().gap(px(8.0))
                .when(radio_ready > 0, |el| {
                    el.child(
                        div()
                            .id("q-radio-add-5")
                            .h(px(30.0)).px(px(12.0)).rounded(px(999.0))
                            .bg(p.badge_bg).border_1().border_color(p.badge_border)
                            .flex().items_center().gap(px(6.0)).cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .child(icon_svg("radio", 13.0, p.accent))
                            .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "queue.radio_queue_5")))
                            .on_click(cx.listener(|this, _, _, cx| { this.queue_orbit_radio_batch(5); cx.notify(); })),
                    )
                })
                .child(
                    div()
                        .id("q-radio-more")
                        .size(px(32.0)).rounded(px(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .when(menu_open, |el| el.bg(p.active_glass))
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("ellipsis", 16.0, if menu_open { p.accent } else { p.subtle }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_ui.header_menu_open = false;
                            this.queue_ui.row_menu_slot = None;
                            this.queue_ui.radio_menu_open = !this.queue_ui.radio_menu_open;
                            cx.notify();
                        })),
                ),
        );

    if menu_open {
        let seed_id = app.current_track().map(|t| t.id.clone()).unwrap_or_default();
        let pop = div()
            .id("q-radio-popover")
            .absolute().bottom(px(64.0)).right_0().w(px(220.0)).p(px(6.0))
            .rounded(px(12.0)).bg(p.modal).border_1().border_color(p.edge).shadow_lg()
            .flex().flex_col().gap(px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(queue_menu_item("qr-add-5", "radio", t(loc, "queue.radio_queue_5"), false, p, |this, _| this.queue_orbit_radio_batch(5), cx))
            .child(queue_menu_item("qr-seed", "orbit", t(loc, "queue.radio_seed_cur"), false, p, move |this, _| { this.queue_ui.close_menus(); this.start_orbit_radio_from(&seed_id); }, cx))
            .child(queue_menu_item("qr-lens", "compass", t(loc, "queue.open_lens"), false, p, |this, _| { this.queue_ui.close_menus(); this.modal = Some(ModalKind::FacetLens); }, cx));
        footer = footer.child(deferred(pop).with_priority(3));
    }
    footer.into_any_element()
}

fn toolbar_icon_btn(
    id: &'static str,
    ico: &'static str,
    active: bool,
    p: Palette,
    on_press: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .size(px(32.0)).rounded(px(999.0))
        .flex().items_center().justify_center().cursor_pointer()
        .when(active, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 15.5, if active { p.accent } else { p.subtle }))
        .on_click(cx.listener(move |this, _, _, cx| { on_press(this); cx.notify(); }))
        .into_any_element()
}
