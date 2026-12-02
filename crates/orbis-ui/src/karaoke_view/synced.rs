use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, StyledText, div,
};
use orbis_types::ParsedLyrics;
use std::ops::Range;

pub(super) fn render_synced_karaoke(
    app: &OrbisApp,
    parsed: &ParsedLyrics,
    elapsed: f64,
    duration: f64,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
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
            // Highlight words inside one StyledText so active and inactive lines share identical layout and wrapping.
            let words = parsed.karaoke_words(i, elapsed, duration);
            let highlights = word_highlights(&line.text, &words, dim, p.accent);
            row.text_color(dim).child(StyledText::new(line.text.clone()).with_highlights(highlights)).into_any_element()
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

pub(super) fn word_highlights(text: &str, words: &[(String, f32)], dim: Rgba, accent: Rgba) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut cursor = 0;
    let mut out = Vec::with_capacity(words.len());
    for (w, fill) in words {
        if w.is_empty() {
            continue;
        }
        if let Some(rel) = text[cursor..].find(w.as_str()) {
            let start = cursor + rel;
            let end = start + w.len();
            out.push((start..end, HighlightStyle { color: Some(mix(dim, accent, *fill).into()), ..Default::default() }));
            cursor = end;
        }
    }
    out
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }
}
