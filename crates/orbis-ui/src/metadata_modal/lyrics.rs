use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};
use orbis_types::ParsedLyrics;

pub(super) fn render_lyrics_preview(parsed: &ParsedLyrics, source: &str, p: Palette) -> AnyElement {
    let preview: Vec<AnyElement> = parsed
        .lines
        .iter()
        .take(10)
        .map(|l| {
            div()
                .text_size(p.text(12.2))
                .text_color(p.subtle)
                .child(l.text.clone())
                .into_any_element()
        })
        .collect();
    let badge = if parsed.synced {
        format!("{source} · Synced Karaoke")
    } else {
        source.to_string()
    };
    div()
        .p(p.px(12.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .flex_col()
        .gap(p.px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(p.text(10.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child("LYRICS"),
                )
                .child(
                    div()
                        .text_size(p.text(10.6))
                        .text_color(p.muted)
                        .child(badge),
                ),
        )
        .child(div().flex().flex_col().gap(p.px(3.0)).children(preview))
        .when(parsed.lines.len() > 10, |el| {
            el.child(
                div()
                    .text_size(p.text(11.0))
                    .text_color(p.muted)
                    .child(format!(
                        "+{} more lines — open Karaoke mode to sing along",
                        parsed.lines.len() - 10
                    )),
            )
        })
        .into_any_element()
}
