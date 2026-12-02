mod synced;
#[cfg(test)]
mod tests;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::{LocaleId, ParsedLyrics};
use std::time::Instant;
use synced::render_synced_karaoke;

impl OrbisApp {
    /// Scrolls the lyrics in step with playback: in the last moments of a line the view eases toward the
    /// next one, so the move is as continuous as the word fill. Big jumps (seek, opening) glide in instead.
    /// Returns `true` while it moves, so frames keep coming at display rate.
    pub(crate) fn step_karaoke_glide(&mut self, now: Instant) -> bool {
        if !self.karaoke_open {
            self.karaoke_glide_at = None;
            return false;
        }
        let dt = self.karaoke_glide_at.map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32()).min(1.0 / 30.0);
        self.karaoke_glide_at = Some(now);
        let Some(cur) = self.current_track() else { return false };
        let Some((_, parsed)) = self.track_parsed_lyrics(&cur.id) else { return false };
        if !parsed.synced || parsed.lines.is_empty() {
            return false;
        }
        let elapsed = self.audio.elapsed();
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
            in_glide || arming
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
    let elapsed = app.audio.elapsed();

    let stage_body = match app.track_parsed_lyrics(&cur.id) {
        Some((_, parsed)) if parsed.synced => render_synced_karaoke(app, parsed, elapsed, cur.duration, p, cx),
        Some((_, parsed)) => render_plain_lyrics(parsed, p),
        None => render_no_lyrics(&cur.id, busy, app.session.locale, p, cx),
    };
    let left = if app.layout.sidebar_pinned() { app.layout.sidebar_w } else { 0.0 };

    div()
        .id("karaoke-overlay")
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
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation()) // lyrics auto-scroll only; keep the grid underneath still
        .child(div().flex_1().min_h(p.px(0.0)).w_full().px(p.px(32.0)).pt(p.px(56.0)).pb(p.px(20.0)).flex().flex_col().child(stage_body))
        .into_any_element()
}

fn render_plain_lyrics(parsed: &ParsedLyrics, p: Palette) -> AnyElement {
    let lines: Vec<AnyElement> = parsed
        .lines
        .iter()
        .map(|l| div().w_full().text_center().text_size(p.text(20.0)).line_height(p.px(30.0)).text_color(p.ink).child(l.text.clone()).into_any_element())
        .collect();
    div().id("kar-plain-scroll").w_full().h_full().overflow_y_scroll().pr(p.px(12.0)).flex().flex_col().gap(p.px(8.0)).children(lines).into_any_element()
}

/// Title-bar "Refresh Sync" (left of the karaoke ✕): only while karaoke shows plain, unsynced lyrics.
pub fn render_refresh_sync_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let cur = app.current_track()?;
    let (_, parsed) = app.track_parsed_lyrics(&cur.id)?;
    if parsed.synced {
        return None;
    }
    let loc = app.session.locale;
    let busy = app.engine_ui.meta.busy_tracks.contains(&cur.id);
    let tid = cur.id.clone();
    Some(
        div()
            .id("kar-sync-ai")
            .h(p.px(28.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(icon_svg("sparkles", 11.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(if busy {
                t(loc, "karaoke.syncing")
            } else {
                t(loc, "karaoke.refresh_sync")
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.generate_track_metadata_ai(tid.clone(), false, cx);
                cx.notify();
            }))
            .into_any_element(),
    )
}

fn render_no_lyrics(track_id: &str, busy: bool, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let tid = track_id.to_string();
    div()
        .w_full()
        .py(p.px(48.0))
        .px(p.px(24.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(12.0))
        .child(icon_svg("mic-vocal", 30.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "karaoke.none")))
        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(t(loc, "karaoke.none_hint")))
        .child(
            div()
                .id("kar-fetch-btn")
                .mt(p.px(4.0))
                .h(p.px(36.0))
                .px(p.px(18.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg("sparkles", 13.5 * p.m.zoom, p.primary_ink))
                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(if busy {
                    t(loc, "karaoke.fetching")
                } else {
                    t(loc, "karaoke.fetch")
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_track_metadata_ai(tid.clone(), false, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}
