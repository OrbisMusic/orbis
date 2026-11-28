mod controls;
mod empty;
mod ops;
mod row;
pub mod state;

pub use state::HistoryViewState;

use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use controls::{render_filter_control, render_header_menu_btn};
use empty::render_empty_state;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, px, uniform_list,
};
use row::{render_history_row, render_history_table_header};
use state::{filter_history, now_unix_secs};

pub fn render_history_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let total = app.session.play_history.len();
    let visible_ids: Vec<u64> =
        filter_history(&app.session.play_history, &app.history_view.filter, |id| {
            app.track_by_id(id)
        })
        .into_iter()
        .map(|e| e.id)
        .collect();
    let shown = visible_ids.len();
    let has_menu = app.history_view.has_open_menu();
    let now_unix = now_unix_secs();

    let count_text = if shown != total {
        let (s, tot) = (shown.to_string(), total.to_string());
        tf(
            loc,
            "history.filtered_plays",
            &[("shown", &s), ("total", &tot)],
        )
    } else if total == 1 {
        t(loc, "history.one_play").to_string()
    } else {
        let n = total.to_string();
        tf(loc, "history.many_plays", &[("n", &n)])
    };

    let header = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .flex()
        .items_start()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.text(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "history.title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.text(36.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(
                    div()
                        .mt(p.px(5.0))
                        .text_size(p.text(13.0))
                        .text_color(p.muted)
                        .child(count_text),
                ),
        )
        .when(total > 0, |el| {
            el.child(
                div()
                    .mt(p.px(4.0))
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(render_filter_control(app, p, cx))
                    .child(render_header_menu_btn(app, p, cx)),
            )
        });

    let body = if shown == 0 {
        div()
            .id("history-empty-scroll")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .child(render_empty_state(total > 0, p, app, cx))
            .into_any_element()
    } else {
        uniform_list(
            "history-rows-scroll",
            shown,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let is_playing = this.is_playing();
                let active_id = this.history_view.active_entry_id;
                let mut rows = Vec::with_capacity(range.len());
                for idx in range {
                    if let Some(&eid) = visible_ids.get(idx)
                        && let Some(entry) = this.session.play_history.iter().find(|e| e.id == eid)
                        && let Some(tr) = this.track_by_id(&entry.track_id)
                    {
                        let is_active = active_id == Some(eid)
                            && this.current_track().is_some_and(|c| c.id == tr.id);
                        rows.push(render_history_row(
                            entry,
                            tr,
                            is_active,
                            is_active && is_playing,
                            now_unix,
                            this,
                            p,
                            cx,
                        ));
                    }
                }
                rows
            }),
        )
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .pb(p.px(36.0))
        .into_any_element()
    };

    let backdrop = div()
        .id("history-popover-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.history_view.close_menus();
                cx.notify();
            }),
        );

    div()
        .id("history-page")
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().flex_shrink_0().child(header))
        .when(total > 0, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .child(render_history_table_header(app, p)),
            )
        })
        .child(body)
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}
