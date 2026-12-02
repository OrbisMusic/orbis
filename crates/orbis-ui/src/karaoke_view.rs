use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div};
use orbis_types::{LocaleId, ParsedLyrics};
use std::time::Instant;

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
        // Only the time-driven glide may set the offset outright; seeks, clicks and resizes catch up softly.
        if gap.abs() > f32::from(row.size.height) * 1.5 || (!in_glide && gap.abs() >= 0.1) {
            off.y += (target - off.y) * (1.0 - (-10.0 * dt).exp());
        } else if in_glide {
            off.y = target;
        } else {
            return in_glide;
        }
        scroll.set_offset(off);
        true
    }
}

/// Eased 0..1 share of the move from the current line to the next: it starts `GLIDE_SECS` before the next
/// line (or half a short line) and ends exactly when that line becomes active.
fn glide_progress(elapsed: f64, cur_start: f64, next_start: f64) -> f32 {
    const GLIDE_SECS: f64 = 0.6;
    let span = GLIDE_SECS.min((next_start - cur_start) * 0.5).max(0.05);
    let x = ((elapsed - (next_start - span)) / span).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x) // smoothstep: no velocity jump at either end
}

/// Karaoke panel over the main content area (right of the sidebar) above the Player Bar using pre-parsed lyrics (zero per-frame LRC parsing).
pub fn render_karaoke_overlay(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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

fn render_synced_karaoke(app: &OrbisApp, parsed: &ParsedLyrics, elapsed: f64, duration: f64, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let active = parsed.active_index(elapsed);
    let first_start = parsed.lines.first().map_or(0.0, |l| l.start_sec - parsed.offset_sec);
    // A music row before the first line when the song opens with an instrumental intro.
    let has_intro = first_start > 1.0;
    let scroll = app.shell.scroll_handle("karaoke-lyrics");
    let half_h = scroll.bounds().size.height / 2.0;

    let dim = Rgba { a: 0.5, ..p.ink };
    let intro = has_intro.then(|| {
        let prog = active.is_none().then(|| (elapsed / first_start).clamp(0.0, 1.0) as f32);
        render_music_row(prog, dim, p)
            .id("kar-intro")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.seek_to(0.0);
                cx.notify();
            }))
            .into_any_element()
    });

    let rows = parsed.lines.iter().enumerate().map(|(i, line)| {
        let is_active = active == Some(i);
        let seek_ts = (line.start_sec - parsed.offset_sec).max(0.0);
        let seek = cx.listener(move |this, _, _, cx| {
            this.seek_to(seek_ts);
            cx.notify();
        });
        let past = active.is_some_and(|a| i < a);
        if line.text.is_empty() {
            let prog = is_active.then(|| parsed.line_progress(i, elapsed, duration));
            return render_music_row(prog, dim, p).id(("kar-line", i)).cursor_pointer().on_click(seek).opacity(if past { 0.6 } else { 1.0 }).into_any_element();
        }
        let row = div()
            .id(("kar-line", i))
            .cursor_pointer()
            .on_click(seek)
            .w_full()
            .py(p.px(8.0))
            .text_center()
            .text_size(p.text(24.0))
            .line_height(p.px(34.0))
            .font_weight(FontWeight::MEDIUM);
        if is_active {
            // Each word fades from dim to accent as it is sung. Colour is the only effect.
            let words = parsed.karaoke_words(i, elapsed, duration);
            row.flex()
                .flex_wrap()
                .justify_center()
                .gap_x(p.px(7.0))
                .children(words.into_iter().map(|(w, fill)| div().text_color(mix(dim, p.accent, fill)).child(w)))
                .into_any_element()
        } else {
            row.text_color(Rgba { a: if past { 0.35 } else { 0.6 }, ..p.ink }).child(line.text.clone()).into_any_element()
        }
    });

    div()
        .id("kar-lyrics-scroll")
        .size_full()
        .overflow_hidden()
        .track_scroll(&scroll)
        .pt(half_h)
        .pb(half_h)
        .flex()
        .flex_col()
        .children(intro)
        .children(rows)
        .into_any_element()
}

/// Instrumental row: a note and three dots that light up in turn while the break plays.
/// `progress` is `Some(0..1)` only while this break is the active row.
fn render_music_row(progress: Option<f32>, dim: Rgba, p: Palette) -> gpui::Div {
    let lit = progress.is_some();
    div()
        .w_full()
        .py(p.px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(10.0))
        .child(icon_svg("music-2", 20.0 * p.m.zoom, if lit { p.accent } else { dim }))
        .children((0..3).map(|k| {
            let fill = progress.map_or(0.0, |t| (t * 3.0 - k as f32).clamp(0.0, 1.0));
            div().size(p.px(9.0)).rounded(p.r(999.0)).bg(mix(dim, p.accent, fill))
        }))
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }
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
pub fn render_refresh_sync_btn(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Option<AnyElement> {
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

fn render_no_lyrics(track_id: &str, busy: bool, loc: LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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

#[cfg(test)]
mod tests {
    use super::glide_progress;

    #[test]
    fn glide_holds_then_eases_and_lands_on_the_flip() {
        assert_eq!(glide_progress(5.0, 0.0, 10.0), 0.0); // mid-line: still
        assert!((glide_progress(9.7, 0.0, 10.0) - 0.5).abs() < 1e-4); // halfway through the 0.6s glide
        assert_eq!(glide_progress(10.0, 0.0, 10.0), 1.0); // lands as the next line activates
        // A 0.6s line glides over its second half only.
        assert_eq!(glide_progress(0.25, 0.0, 0.6), 0.0);
        assert!(glide_progress(0.45, 0.0, 0.6) > 0.0 && glide_progress(0.45, 0.0, 0.6) < 1.0);
    }
}
