use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::format_clock;

/// Pure calculation of remaining playback seconds from `slot` (at `elapsed`) through queue end.
pub fn remaining_duration_secs(durations: &[f64], slot: usize, elapsed: f64) -> f64 {
    let Some(&cur_dur) = durations.get(slot) else {
        return 0.0;
    };
    let cur_rem = (cur_dur - elapsed.max(0.0)).max(0.0);
    let upcoming: f64 = durations.get(slot + 1..).unwrap_or(&[]).iter().copied().sum();
    cur_rem + upcoming
}

/// Remaining playback duration (seconds) across the active queue from the current position.
pub fn remaining_queue_secs(app: &OrbisApp) -> f64 {
    if app.session.queue.is_empty() {
        return 0.0;
    }
    let durations: Vec<f64> = app
        .session
        .queue
        .iter()
        .map(|id| app.track_by_id(id).map_or(0.0, |t| t.duration))
        .collect();
    remaining_duration_secs(&durations, app.session.slot, app.session.elapsed)
}

pub fn queue_action_label(base: &str, rem_secs: f64, show_time: bool) -> String {
    if show_time && rem_secs >= 1.0 {
        format!("{base} ({})", format_clock(rem_secs))
    } else {
        base.into()
    }
}

/// Shared inline quick-action bar revealed when hovering a track row:
/// Play Now, Add Next, Queue, and Start Radio. Pinned `right_offset` from the row's right edge.
#[allow(clippy::too_many_arguments)]
pub fn render_row_hover_actions(
    row_key: &str,
    track_id: &str,
    is_playing: bool,
    right_offset: f32,
    on_play: impl Fn(&mut OrbisApp) + 'static,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    row_hover_bar(row_key, track_id, is_playing, on_play, app, p, cx).right(p.px(right_offset)).into_any_element()
}

/// The quick-action bar, absolutely positioned on the row's full height; the caller sets left/right.
pub fn row_hover_bar(
    row_key: &str,
    track_id: &str,
    is_playing: bool,
    on_play: impl Fn(&mut OrbisApp) + 'static,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let compact = app.modal.is_some() || app.layout.content_w < 780.0;
    let wide = !compact && app.layout.content_w >= 960.0;
    let rem_secs = remaining_queue_secs(app);
    let loc = app.session.locale;

    let play_btn = div()
        .id(SharedString::from(format!("hact-play-{row_key}")))
        .when(compact, |el| el.icon_tip(t(loc, if is_playing { "hero.pause" } else { "track.play" }), p))
        .h(p.px(26.0))
        .px(p.px(if compact { 7.0 } else { 10.0 }))
        .rounded(p.r(7.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(if is_playing { "pause-fill" } else { "play-fill" }, 11.5 * p.m.zoom, p.primary_ink))
        .when(!compact, |el| {
            el.child(
                div()
                    .text_size(p.text(11.6))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if is_playing { t(loc, "hero.pause") } else if wide { t(loc, "queue.play_now") } else { t(loc, "track.play") }),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_play(this);
            cx.notify();
        }));

    let sec_btn = |suffix: &str,
                   ico: &'static str,
                   label: String,
                   action: fn(&mut OrbisApp, &str),
                   cx: &mut Context<OrbisApp>| {
        let tid = track_id.to_string();
        div()
            .id(SharedString::from(format!("hact-{suffix}-{row_key}")))
            .when(compact, |el| el.icon_tip(label.clone(), p))
            .h(p.px(26.0))
            .px(p.px(if compact { 7.0 } else { 9.0 }))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .text_color(p.ink)
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 12.5 * p.m.zoom, p.accent))
            .when(!compact, |el| {
                el.child(div().text_size(p.text(11.6)).font_weight(FontWeight::MEDIUM).child(label))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                action(this, &tid);
                cx.notify();
            }))
    };

    div()
        .id(SharedString::from(format!("hact-bar-{row_key}")))
        .absolute()
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
        .child(
            div()
                .h(p.px(34.0))
                .px(p.px(4.0))
                .rounded(p.r(10.0))
                .bg(p.modal)
                .border(p.bw())
                .border_color(p.badge_border)
                .shadow_md()
                .flex()
                .items_center()
                .gap(p.px(3.0))
                .child(play_btn)
                .child(sec_btn("next", "list-music", t(loc, "track.add_next").into(), OrbisApp::play_track_next, cx))
                .child(sec_btn("q", "plus", queue_action_label(t(loc, "nav.queue"), rem_secs, wide), OrbisApp::enqueue, cx))
                .child(sec_btn(
                    "rad",
                    "radio",
                    if wide { t(loc, "track.start_radio").into() } else { t(loc, "track.radio").into() },
                    OrbisApp::start_orbit_radio_from,
                    cx,
                )),
        )
}

/// Reusable `.on_hover` handler factory to bind any track row to `OrbisApp::hovered_track_row`.
pub fn bind_row_hover(
    row_key: String,
    cx: &mut Context<OrbisApp>,
) -> impl Fn(&bool, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, hovered: &bool, _, cx| {
        if *hovered {
            if this.hovered_track_row.as_deref() != Some(row_key.as_str()) {
                this.hovered_track_row = Some(row_key.clone());
                cx.notify();
            }
        } else if this.hovered_track_row.as_deref() == Some(row_key.as_str()) {
            this.hovered_track_row = None;
            cx.notify();
        }
        for tv in [&mut this.tracks_view, &mut this.favorites_view.table, &mut this.artists_view.table, &mut this.album_table, &mut this.genre_table, &mut this.playlist_table, &mut this.mix_table] {
            if !*hovered && tv.actions_row.as_deref() == Some(row_key.as_str()) {
                tv.actions_row = None;
                cx.notify();
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{queue_action_label, remaining_duration_secs};

    #[test]
    fn formats_queue_action_label_with_and_without_remaining_time() {
        assert_eq!(queue_action_label("Queue", 0.0, true), "Queue");
        assert_eq!(queue_action_label("Queue", 81.0, true), "Queue (1:21)");
        assert_eq!(queue_action_label("Queue", 81.0, false), "Queue");
    }

    #[test]
    fn calculates_remaining_queue_duration_across_edge_cases() {
        assert_eq!(remaining_duration_secs(&[], 0, 10.0), 0.0);
        assert_eq!(remaining_duration_secs(&[200.0, 150.0, 90.0], 0, 50.0), 390.0);
        assert_eq!(remaining_duration_secs(&[200.0, 150.0], 0, 260.0), 150.0);
        assert_eq!(remaining_duration_secs(&[200.0, 150.0], 1, 30.0), 120.0);
        assert_eq!(remaining_duration_secs(&[200.0], 5, 0.0), 0.0);
    }
}
