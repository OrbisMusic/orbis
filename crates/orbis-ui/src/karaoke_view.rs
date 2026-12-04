mod empty;
mod synced;
#[cfg(test)]
mod tests;

use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use empty::render_no_lyrics;
pub use empty::render_refresh_sync_btn;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba, ScrollWheelEvent, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder, px,
};
use std::time::{Duration, Instant};
pub(crate) use synced::render_topbar_controls;
use synced::{render_plain_lyrics, render_synced_karaoke};

impl OrbisApp {
    pub(crate) fn karaoke_extra_offset(&self, track_id: &str) -> f64 {
        self.karaoke_offset.as_ref().filter(|(id, _)| id == track_id).map_or(0.0, |(_, off)| *off)
    }

    pub(crate) fn karaoke_elapsed(&self, track_id: &str) -> f64 {
        (self.audio.elapsed() + self.karaoke_extra_offset(track_id)).max(0.0)
    }

    pub(crate) fn bump_karaoke_offset(&mut self, track_id: &str, delta: f64, cx: &mut Context<'_, Self>) {
        let next = if delta == 0.0 { 0.0 } else { (self.karaoke_extra_offset(track_id) + delta).clamp(-5.0, 5.0) };
        self.karaoke_offset = (next.abs() >= 0.01).then(|| (track_id.to_string(), next));
        self.karaoke_peek_until = Some(Instant::now() + Duration::from_millis(1400));
        cx.spawn(async move |this, cx| {
            gpui::Timer::after(Duration::from_millis(1400)).await;
            let _ = this.update(cx, |app, cx| {
                if app.karaoke_peek_until.is_some_and(|u| u <= Instant::now()) {
                    app.karaoke_peek_until = None;
                    app.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
                }
            });
        })
        .detach();
    }

    /// Scrolls the lyrics in step with playback: in the last moments of a line the view eases toward the
    /// next one, so the move is as continuous as the word fill. Big jumps (seek, opening) glide in instead.
    /// Returns `true` while it moves, so frames keep coming at display rate.
    pub(crate) fn step_karaoke_glide(&mut self, now: Instant) -> bool {
        if !self.karaoke_open || self.mini_player.active || self.wizard.active {
            self.karaoke_glide_at = None;
            self.karaoke_manual_until = None;
            self.karaoke_hovered = false;
            self.karaoke_controls_alpha = 0.0;
            self.karaoke_peek_until = None;
            return false;
        }
        let dt = self.karaoke_glide_at.map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32()).min(1.0 / 30.0);
        self.karaoke_glide_at = Some(now);
        let peeking = self.karaoke_peek_until.is_some_and(|u| now < u);
        if !peeking {
            self.karaoke_peek_until = None;
        }
        let target_alpha = if self.karaoke_hovered || peeking { 1.0 } else { 0.0 };
        let da = target_alpha - self.karaoke_controls_alpha;
        let fading = da.abs() >= 0.01;
        if fading {
            self.karaoke_controls_alpha += da * (1.0 - (-12.0 * dt).exp());
        } else {
            self.karaoke_controls_alpha = target_alpha;
        }
        if self.karaoke_manual_until.is_some_and(|u| now < u) {
            return fading;
        }
        self.karaoke_manual_until = None;
        let Some(cur) = self.current_track() else { return fading };
        let Some((_, parsed)) = self.track_parsed_lyrics(&cur.id) else { return fading };
        if !parsed.synced || parsed.lines.is_empty() {
            return fading;
        }
        let elapsed = self.karaoke_elapsed(&cur.id);
        let active = parsed.active_index(elapsed);
        let has_intro = parsed.lines[0].start_sec - parsed.offset_sec > 1.0;
        // Elapsed time at which `active_index` flips to line `i` (it adds the offset and a 40ms lead).
        let flip_at = |i: usize| parsed.lines.get(i).map(|l| l.start_sec - parsed.offset_sec - 0.04);
        let (cur_row, cur_start, next_start) = match active {
            Some(a) => (a + usize::from(has_intro), flip_at(a).unwrap_or(0.0), flip_at(a + 1)),
            None => (0, 0.0, has_intro.then(|| flip_at(0)).flatten()),
        };
        let scroll = self.shell.scroll_handle("karaoke-lyrics");
        // No bounds yet on the first frame after opening: ask for one more frame to measure.
        let Some(row) = scroll.bounds_for_item(cur_row) else { return true };
        let t = next_start.map_or(0.0, |ns| glide_progress(elapsed, cur_start, ns));
        let mut focus_y = row.center().y;
        if t > 0.0
            && let Some(next) = scroll.bounds_for_item(cur_row + 1)
        {
            focus_y += (next.center().y - focus_y) * t;
        }
        let target = scroll.bounds().center().y - focus_y;
        let mut off = scroll.offset();
        let gap = f32::from(target - off.y);
        let in_glide = t > 0.0 && t < 1.0 && self.is_playing();
        // Wake 120Hz slightly before the glide window opens so the first frame isn't delayed by the 30Hz idle tick.
        let arming = self.is_playing() && next_start.is_some_and(|ns| elapsed >= ns - glide_span(cur_start, ns) - 0.05 && elapsed < ns);
        // Always ease the scroll offset toward `target` so audio-clock jitter and 30Hz->120Hz wakeups never step raw pixels.
        if gap.abs() >= 0.04 {
            off.y += (target - off.y) * (1.0 - (-10.0 * dt).exp());
            scroll.set_offset(off);
            true
        } else {
            if gap != 0.0 {
                off.y = target;
                scroll.set_offset(off);
            }
            in_glide || arming || fading
        }
    }
}

fn glide_span(cur_start: f64, next_start: f64) -> f64 {
    const GLIDE_SECS: f64 = 0.85;
    GLIDE_SECS.min((next_start - cur_start) * 0.6).max(0.05)
}

/// Eased 0..1 share of the move from the current line to the next: it starts `GLIDE_SECS` before the next
/// line (or 60% of a short line) and ends exactly when that line becomes active.
fn glide_progress(elapsed: f64, cur_start: f64, next_start: f64) -> f32 {
    let span = glide_span(cur_start, next_start);
    let x = ((elapsed - (next_start - span)) / span).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x) // smoothstep: no velocity jump at either end
}

/// Karaoke panel over the main content area (right of the sidebar) above the Player Bar using pre-parsed lyrics (zero per-frame LRC parsing).
pub fn render_karaoke_overlay(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let Some(cur) = app.current_track() else {
        return div().into_any_element();
    };
    let busy = app.engine_ui.meta.busy_tracks.contains(&cur.id);
    let elapsed = app.karaoke_elapsed(&cur.id);
    let clear = Rgba { a: 0.0, ..p.canvas };
    let parsed_opt = app.track_parsed_lyrics(&cur.id);
    let has_synced = parsed_opt.is_some_and(|(_, l)| l.synced);

    let stage_body = match parsed_opt {
        Some((_, parsed)) if parsed.synced => render_synced_karaoke(app, &cur.id, parsed, elapsed, cur.duration, p, cx),
        Some((_, parsed)) => render_plain_lyrics(parsed, p),
        None => render_no_lyrics(&cur.id, busy, app.is_ai_configured(), app.session.locale, p, cx),
    };
    let left = if app.layout.sidebar_pinned() { app.layout.sidebar_w } else { 0.0 };
    let edge_fade = |top: bool| {
        let (h1, p0a, h2, p0b, c2, p1b) =
            if top { (104.0, 0.52, 168.0, 0.33, clear, 1.0) } else { (52.0, 0.0, 116.0, 0.0, Rgba { a: 0.92, ..p.canvas }, 0.78) };
        let layer = |h: f32, c0: Rgba, p0: f32, c1: Rgba, p1: f32| {
            let d = div().absolute().left_0().right_0().h(p.px(h)).bg(linear_gradient(180.0, linear_color_stop(c0, p0), linear_color_stop(c1, p1)));
            if top { d.top_0() } else { d.bottom_0() }
        };
        if top {
            div().child(layer(h1, p.canvas, p0a, clear, 1.0)).child(layer(h2, Rgba { a: 0.96, ..p.canvas }, p0b, c2, p1b))
        } else {
            div().child(layer(h1, clear, p0a, p.canvas, 1.0)).child(layer(h2, clear, p0b, c2, p1b))
        }
    };

    div()
        .id("karaoke-overlay")
        .on_hover(cx.listener(|this, hovered, _, cx| {
            if this.karaoke_hovered != *hovered {
                this.karaoke_hovered = *hovered;
                this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
            }
        }))
        // Nothing underneath gets clicks or hover; root drags track at window level, so they survive this.
        .occlude()
        .absolute()
        .top_0()
        .left(p.px(left))
        .right_0()
        .bottom(p.px(app.layout.player_h))
        .bg(p.canvas)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(div().absolute().inset_0().bg(linear_gradient(225.0, linear_color_stop(Rgba { a: 0.08, ..p.accent }, 0.0), linear_color_stop(clear, 0.62))))
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
            cx.stop_propagation();
            let dy = f32::from(ev.delta.pixel_delta(px(20.0)).y);
            if dy.abs() < 0.01 {
                return;
            }
            let scroll = this.shell.scroll_handle("karaoke-lyrics");
            let min_y = -f32::from(scroll.max_offset().height).max(0.0);
            let mut off = scroll.offset();
            off.y = px((f32::from(off.y) + dy).clamp(min_y, 0.0));
            scroll.set_offset(off);
            this.karaoke_manual_until = Some(Instant::now() + Duration::from_secs(3));
            this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
        }))
        .child(div().relative().flex_1().min_h(p.px(0.0)).w_full().px(p.px(32.0)).pt(p.px(56.0)).pb(p.px(20.0)).flex().flex_col().child(stage_body))
        .when(has_synced, |el| el.child(edge_fade(true)).child(edge_fade(false)))
        .into_any_element()
}
