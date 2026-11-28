mod footer;
mod header;
mod logic;
mod menu;
mod ops;
mod radio_footer;
mod row;

pub use logic::QueueUiState;

use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use footer::render_empty_state;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use header::{render_header, render_section_divider};
use logic::{count_orbit_radio_candidates, format_remaining_duration, remaining_summary_with};
use radio_footer::render_orbit_radio_footer;
use row::{QueueRowRole, render_queue_row};
use std::collections::HashSet;

pub fn render_queue_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let queue_len = app.session.queue.len();
    let slot = app.session.slot.min(queue_len.saturating_sub(1));
    let (rem_count, rem_secs) =
        remaining_summary_with(&app.session.queue, slot, app.session.elapsed, |id| {
            app.track_by_id(id)
        });
    let history_count = if queue_len == 0 { 0 } else { slot };
    let upcoming_count = queue_len.saturating_sub(slot + 1);

    let summary_text = if rem_count == 0 {
        t(loc, "queue.empty_summary").to_string()
    } else {
        let (n, dur) = (rem_count.to_string(), format_remaining_duration(rem_secs));
        let key = if rem_count == 1 {
            "queue.remaining_one"
        } else {
            "queue.remaining_many"
        };
        tf(loc, key, &[("n", &n), ("dur", &dur)])
    };

    let liked_set: HashSet<&str> = app.session.liked.iter().map(String::as_str).collect();
    let mut history_rows: Vec<AnyElement> = Vec::new();
    if app.queue_ui.show_history && history_count > 0 {
        let hist_start = history_count.saturating_sub(100);
        for idx in hist_start..history_count {
            if let Some(tr) = app.track_by_id(&app.session.queue[idx]) {
                history_rows.push(render_queue_row(
                    app,
                    tr,
                    idx,
                    QueueRowRole::History,
                    liked_set.contains(tr.id.as_str()),
                    p,
                    cx,
                ));
            }
        }
    }

    let upcoming_cap = app.queue_ui.upcoming_cap();
    let shown_upcoming_end = (slot + 1 + upcoming_cap).min(queue_len);
    let hidden_upcoming = queue_len.saturating_sub(shown_upcoming_end);
    let mut active_and_upcoming: Vec<AnyElement> = Vec::new();
    if queue_len > 0 {
        if let Some(cur) = app.track_by_id(&app.session.queue[slot]) {
            active_and_upcoming.push(render_queue_row(
                app,
                cur,
                slot,
                QueueRowRole::Current,
                liked_set.contains(cur.id.as_str()),
                p,
                cx,
            ));
        }
        for idx in (slot + 1)..shown_upcoming_end {
            if let Some(tr) = app.track_by_id(&app.session.queue[idx]) {
                active_and_upcoming.push(render_queue_row(
                    app,
                    tr,
                    idx,
                    QueueRowRole::Upcoming,
                    liked_set.contains(tr.id.as_str()),
                    p,
                    cx,
                ));
            }
        }
        if hidden_upcoming > 0 {
            let n = hidden_upcoming.to_string();
            active_and_upcoming.push(
                div()
                    .id("q-show-more")
                    .mt(p.px(8.0))
                    .h(p.px(34.0))
                    .px(p.px(16.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                    .text_size(p.text(12.4))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(tf(loc, "common.show_more", &[("n", &n)]))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.queue_ui.upcoming_limit = this.queue_ui.upcoming_cap() + 100;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
    }

    let seed = app.current_track();
    let radio_ready = count_orbit_radio_candidates(&app.tracks, seed.map(|t| t.id.as_str()), 8);
    let radio_hint = (app.session.orbit_radio && radio_ready > 0).then(|| {
        let n = radio_ready.to_string();
        let genre = seed
            .map(|t| t.genre.as_str())
            .filter(|g| !g.is_empty())
            .unwrap_or("Library");
        tf(loc, "queue.radio_seed_hint", &[("genre", genre), ("n", &n)])
    });

    let header = render_header(app, &summary_text, history_count, upcoming_count, p, cx);
    let divider = render_section_divider(app, history_count, p, cx);
    let footer = render_orbit_radio_footer(app, radio_ready, radio_hint, p, cx);

    div()
        .id("queue-page-root")
        .w_full()
        .min_h_full()
        .flex()
        .flex_col()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if this.queue_ui.has_open_menu() {
                    this.queue_ui.close_menus();
                    cx.notify();
                }
            }),
        )
        .child(header)
        .when(!history_rows.is_empty(), |el| {
            el.child(
                div()
                    .mb(p.px(14.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(
                        div()
                            .mb(p.px(6.0))
                            .flex()
                            .items_center()
                            .gap(p.px(10.0))
                            .child(
                                div()
                                    .text_size(p.text(11.4))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.muted)
                                    .child(t(loc, "queue.previously_played")),
                            )
                            .child(div().flex_1().h(p.px(1.0)).bg(p.edge)),
                    )
                    .children(history_rows),
            )
        })
        .child(divider)
        .child(
            div()
                .flex_1()
                .min_h(p.px(220.0))
                .pt(p.px(8.0))
                .pb(p.px(28.0))
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .when(active_and_upcoming.is_empty(), |el| {
                    el.child(render_empty_state(app, p, cx))
                })
                .children(active_and_upcoming),
        )
        .child(footer)
        .into_any_element()
}
