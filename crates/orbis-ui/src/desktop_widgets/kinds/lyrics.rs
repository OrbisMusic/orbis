//! Word-synced lyric lines over the wallpaper: previous dimmed, current filling word by word, next.

use super::WidgetCtx;
use crate::desktop_widgets::model::WidgetSize;
use crate::i18n::t;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, px};

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let k = ctx.ink;
    let loc = ctx.app.session.locale;
    let empty = |msg: &'static str| {
        div().size_full().flex().items_center().justify_center().text_size(px(12.0)).text_color(k.subtle).child(t(loc, msg)).into_any_element()
    };
    let Some(tr) = ctx.app.current_track() else { return empty("widgets.nothing_playing") };
    let Some((_, parsed)) = ctx.app.track_parsed_lyrics(&tr.id) else { return empty("widgets.no_lyrics") };
    let elapsed = ctx.app.audio.elapsed();
    let big = match ctx.size() {
        WidgetSize::S => 15.0,
        WidgetSize::M => 19.0,
        WidgetSize::L => 22.0,
    };
    let lw = ctx.w - 32.0;
    let line = |i: usize, alpha: f32, sz: f32| -> AnyElement {
        let text = parsed.lines.get(i).map(|l| l.text.clone()).unwrap_or_default();
        div().w(px(lw)).text_size(px(sz)).font_weight(FontWeight::MEDIUM).text_color(Rgba { a: alpha, ..k.ink }).truncate().child(text).into_any_element()
    };
    if !parsed.synced {
        return div().size_full().p(px(14.0)).flex().flex_col().gap(px(6.0)).children((0..6).map(|i| line(i, 0.85, big * 0.75))).into_any_element();
    }
    let active = parsed.active_index(elapsed).unwrap_or(0);
    let words = parsed.karaoke_words(active, elapsed, tr.duration);
    let current = div().flex().flex_wrap().gap(px(big * 0.28)).children(words.into_iter().map(|(w, fill)| {
        let a = 0.35 + 0.65 * fill.clamp(0.0, 1.0);
        div().text_size(px(big)).font_weight(FontWeight::BOLD).text_color(Rgba { a, ..k.ink }).child(w)
    }));
    let next_lines = if ctx.size() == WidgetSize::L { 3 } else { 1 };
    div()
        .size_full()
        .p(px(16.0))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(8.0))
        .when(active > 0 && ctx.size() != WidgetSize::S, |el| el.child(line(active - 1, 0.35, big * 0.7)))
        .child(current)
        .children((1..=next_lines).map(|d| line(active + d, 0.5 / d as f32, big * 0.7)))
        .into_any_element()
}

use gpui::prelude::FluentBuilder;
