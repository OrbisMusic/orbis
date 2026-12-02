use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div};
use orbis_types::{LyricLine, ParsedLyrics};

pub(super) fn render_synced_karaoke(
    app: &OrbisApp,
    track_id: &str,
    parsed: &ParsedLyrics,
    elapsed: f64,
    duration: f64,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let active = parsed.active_index(elapsed);
    let extra_off = app.karaoke_extra_offset(track_id);
    let first_start = parsed.lines.first().map_or(0.0, |l| l.start_sec - parsed.offset_sec);
    // A music row before the first line when the song opens with an instrumental intro.
    let has_intro = first_start > 1.0;
    let scroll = app.shell.scroll_handle("karaoke-lyrics");
    let half_h = scroll.bounds().size.height / 2.0;

    let dim = Rgba { a: 0.7, ..p.ink };
    let intro = has_intro.then(|| {
        let prog = active.is_none().then(|| (elapsed / first_start).clamp(0.0, 1.0) as f32);
        render_music_row(prog, dim, p)
            .id("kar-intro")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.karaoke_manual_until = None;
                this.seek_to(0.0);
                this.invalidate(Dirty::ClockSecond, cx);
            }))
            .into_any_element()
    });

    let rows = parsed.lines.iter().enumerate().map(|(i, line)| {
        let is_active = active == Some(i);
        let seek_ts = (line.start_sec - parsed.offset_sec - extra_off).max(0.0);
        let seek = cx.listener(move |this, _, _, cx| {
            this.karaoke_manual_until = None;
            this.seek_to(seek_ts);
            this.invalidate(Dirty::ClockSecond, cx);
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
        let row = row.flex().flex_wrap().justify_center().gap_x(p.px(7.0));
        if is_active {
            // Keep a sliding window of ~5 lit words, fading the leading words on long lines.
            let words = parsed.karaoke_words(i, elapsed, duration);
            let head: f32 = words.iter().map(|(_, f)| *f).sum();
            row.children(words.into_iter().enumerate().map(|(idx, (w, fill))| {
                let intensity = word_intensity(idx, head, fill);
                div().text_color(mix(dim, p.accent, intensity)).child(w)
            }))
            .into_any_element()
        } else if past && let Some((fade, extra_head)) = trailing_state(elapsed, parsed.lines.get(i + 1).map(|l| l.start_sec - parsed.offset_sec - 0.04)) {
            // Let the lit tail glide out and dissolve smoothly into past_ink instead of snapping off on line flip.
            let words = line_words(line);
            let base = mix(Rgba { a: 0.35, ..p.ink }, dim, fade);
            let head = words.len() as f32 + extra_head;
            row.children(words.into_iter().enumerate().map(|(idx, w)| {
                let intensity = word_intensity(idx, head, 1.0) * fade;
                div().text_color(mix(base, p.accent, intensity)).child(w)
            }))
            .into_any_element()
        } else {
            // Share the exact same per-word flex layout so lines never reflow or flash when leaving active state.
            let color = Rgba { a: if past { 0.35 } else { 0.7 }, ..p.ink };
            row.text_color(color).children(line_words(line).into_iter().map(|w| div().child(w))).into_any_element()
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

pub(super) fn render_plain_lyrics(parsed: &ParsedLyrics, p: Palette) -> AnyElement {
    let lines =
        parsed.lines.iter().map(|l| div().w_full().text_center().text_size(p.text(20.0)).line_height(p.px(30.0)).text_color(p.ink).child(l.text.clone()));
    div().id("kar-plain-scroll").w_full().h_full().overflow_y_scroll().pr(p.px(12.0)).flex().flex_col().gap(p.px(8.0)).children(lines).into_any_element()
}

pub(crate) fn render_topbar_controls(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let cur = app.current_track()?;
    let (_, parsed) = app.track_parsed_lyrics(&cur.id)?;
    if !parsed.synced {
        return None;
    }
    let tid = cur.id.clone();
    let off = app.karaoke_extra_offset(&cur.id);
    let label = if off.abs() < 0.01 { "0.00s".to_string() } else { format!("{off:+.2}s") };
    let pill = |id: &'static str, text: String| {
        div()
            .id(id)
            .px(p.px(8.0))
            .py(p.px(3.0))
            .rounded(p.r(999.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.badge_bg))
            .active(|s| s.bg(p.active_glass).opacity(0.75))
            .text_size(p.text(11.0))
            .child(text)
    };
    let (tid_m, tid_r, tid_p) = (tid.clone(), tid.clone(), tid);
    let mut bar = div().flex().items_center().gap(p.px(6.0));
    if app.karaoke_manual_until.is_some() {
        bar = bar.child(
            div()
                .id("kar-follow")
                .h(p.px(28.0))
                .px(p.px(11.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .text_size(p.text(11.2))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .active(|s| s.opacity(0.8))
                .child(crate::i18n::t(app.session.locale, "karaoke.follow"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.karaoke_manual_until = None;
                    this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
                })),
        );
    }
    Some(
        bar.child(
            div()
                .h(p.px(28.0))
                .px(p.px(4.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .text_color(p.subtle)
                .flex()
                .items_center()
                .child(pill("kar-off-minus", "-0.25s".into()).on_click(cx.listener(move |this, _, _, cx| {
                    this.bump_karaoke_offset(&tid_m, -0.25, cx);
                    this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
                })))
                .child(pill("kar-off-reset", label).text_color(if off.abs() >= 0.01 { p.accent } else { p.subtle }).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.bump_karaoke_offset(&tid_r, 0.0, cx);
                        this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
                    },
                )))
                .child(pill("kar-off-plus", "+0.25s".into()).on_click(cx.listener(move |this, _, _, cx| {
                    this.bump_karaoke_offset(&tid_p, 0.25, cx);
                    this.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
                }))),
        )
        .into_any_element(),
    )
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

const KEEP_WORDS: f32 = 4.0;
const FADE_WORDS: f32 = 2.0;
const TAIL_FADE_SECS: f64 = 0.55;

fn line_words(line: &LyricLine) -> Vec<String> {
    if line.words.is_empty() { line.text.split_whitespace().map(str::to_string).collect() } else { line.words.iter().map(|w| w.text.clone()).collect() }
}

pub(super) fn trailing_state(elapsed: f64, ended_at: Option<f64>) -> Option<(f32, f32)> {
    let since = elapsed - ended_at?;
    if !(0.0..TAIL_FADE_SECS).contains(&since) {
        return None;
    }
    let u = (since / TAIL_FADE_SECS) as f32;
    let t = 1.0 - u;
    let fade = t * t * (3.0 - 2.0 * t);
    Some((fade, u * (KEEP_WORDS + FADE_WORDS)))
}

pub(super) fn word_intensity(idx: usize, head: f32, fill: f32) -> f32 {
    let behind = (head - (idx as f32 + 1.0)).max(0.0);
    let trail = (1.0 - (behind - KEEP_WORDS).max(0.0) / FADE_WORDS).clamp(0.0, 1.0);
    fill * trail
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }
}
