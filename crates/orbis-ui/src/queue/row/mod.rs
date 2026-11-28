mod controls;
mod drag;
mod main;

use super::logic::{PlayedMeta, format_relative_ago};
use super::menu::render_row_popover;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use controls::render_row_controls;
pub use drag::DraggedQueueSlot;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use main::render_row_main;
use orbis_types::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueRowRole {
    History,
    Current,
    Upcoming,
}

pub fn render_queue_row(
    app: &OrbisApp,
    tr: &Track,
    slot: usize,
    role: QueueRowRole,
    liked: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let is_current = role == QueueRowRole::Current;
    let is_upcoming = role == QueueRowRole::Upcoming;
    let is_history = role == QueueRowRole::History;
    let is_live = is_current && app.is_playing();
    let menu_open = app.queue_ui.row_menu_slot == Some(slot);

    let status_line: Option<String> = if is_current {
        let pct = ((app.session.elapsed / tr.duration.max(0.1)) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;
        let pct_s = pct.to_string();
        Some(tf(
            loc,
            if is_live {
                "queue.playing_pct"
            } else {
                "queue.paused_pct"
            },
            &[("pct", &pct_s)],
        ))
    } else if is_history {
        Some(match app.queue_ui.played_meta.get(&tr.id).copied() {
            Some(PlayedMeta { pct, at }) => {
                let (pct_s, ago) = (pct.to_string(), format_relative_ago(at.elapsed(), loc));
                tf(
                    loc,
                    "queue.played_pct_ago",
                    &[("pct", &pct_s), ("ago", &ago)],
                )
            }
            None => t(loc, "queue.previously_played").into(),
        })
    } else {
        None
    };

    let fmt_badge = (!tr.is_lossy && tr.bit_depth >= 16).then(|| {
        format!(
            "{} {}/{:.0}",
            tr.format,
            tr.bit_depth,
            f64::from(tr.sample_rate) / 1000.0
        )
    });
    let active_tint = Rgba {
        a: if app.session.color_mode.is_light() {
            0.11
        } else {
            0.14
        },
        ..p.accent
    };
    let row_bg = if is_current {
        active_tint
    } else {
        Rgba { a: 0.0, ..p.card }
    };

    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let mut row = div()
        .id(SharedString::from(format!("queue-row-{slot}")))
        .relative()
        .w_full()
        .min_h(p.px(if is_current { 74.0 } else { 62.0 }))
        .px(p.px(14.0))
        .py(p.px(if is_current { 11.0 } else { 8.0 }))
        .rounded(p.r(10.0))
        .bg(row_bg)
        .when(is_current, |el| {
            el.border(p.bw()).border_color(Rgba {
                a: 0.25,
                ..p.accent
            })
        })
        .when(!is_current, |el| {
            el.border_b(p.bw())
                .border_color(p.row_border)
                .hover(|s| s.bg(p.active_glass))
        })
        .when(is_history, |el| el.opacity(0.74))
        .flex()
        .items_center()
        .gap(p.px(12.0));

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
                    style
                        .bg(p.active_glass)
                        .border_t(p.px(2.0))
                        .border_color(p.accent)
                }
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedQueueSlot, _, cx| {
                this.move_queue_slot(dragged.slot, slot);
                cx.notify();
            }));
    }

    row = row
        .child(
            div()
                .w(p.px(18.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(is_current, |el| {
                    el.child(
                        div()
                            .w(p.px(11.0))
                            .h(p.px(3.5))
                            .rounded(p.r(999.0))
                            .bg(p.accent),
                    )
                })
                .when(is_upcoming, |el| {
                    el.child(
                        div()
                            .text_size(p.text(11.0))
                            .text_color(p.muted)
                            .child(slot.saturating_sub(app.session.slot).to_string()),
                    )
                })
                .when(is_history, |el| {
                    el.child(div().size(p.px(5.0)).rounded(p.r(999.0)).bg(p.edge))
                }),
        )
        .child(render_row_main(
            tr,
            slot,
            is_current,
            is_live,
            fmt_badge,
            status_line,
            &mono,
            p,
            cx,
        ));
    row = render_row_controls(row, tr, slot, liked, menu_open, is_upcoming, mono, p, cx);

    if menu_open {
        row = row.child(render_row_popover(app, &tr.id, slot, role, is_live, p, cx));
    }
    row.into_any_element()
}
