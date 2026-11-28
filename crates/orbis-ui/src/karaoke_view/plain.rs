use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::ParsedLyrics;
pub(super) fn render_plain_lyrics(
    parsed: &ParsedLyrics,
    track_id: &str,
    busy: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (tid, z) = (track_id.to_string(), p.m.zoom);
    let lines: Vec<AnyElement> = parsed
        .lines
        .iter()
        .map(|l| {
            div()
                .text_size(p.text(17.5))
                .line_height(p.text(28.0))
                .text_color(p.ink)
                .child(l.text.clone())
                .into_any_element()
        })
        .collect();
    div()
        .id("kar-plain-scroll")
        .w_full()
        .h_full()
        .overflow_y_scroll()
        .pr(p.px(12.0))
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .child(
            div()
                .mb(p.px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .child("Plain unsynced lyrics"),
                )
                .child(
                    div()
                        .id("kar-sync-ai")
                        .h(p.px(28.0))
                        .px(p.px(12.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 11.5 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(11.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(if busy { "Syncing..." } else { "Refresh Sync" }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_track_metadata_ai(tid.clone(), false, cx);
                            cx.notify();
                        })),
                ),
        )
        .children(lines)
        .into_any_element()
}

pub(super) fn render_no_lyrics(
    track_id: &str,
    busy: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (tid, z) = (track_id.to_string(), p.m.zoom);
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
        .child(icon_svg("mic-vocal", 30.0 * z, p.accent))
        .child(
            div()
                .text_size(p.text(16.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child("No lyrics loaded for this track"),
        )
        .child(
            div()
                .text_size(p.text(12.8))
                .text_color(p.subtle)
                .child("Fetch synced karaoke lyrics & detailed metadata via LRCLIB + AI."),
        )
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
                .child(icon_svg("sparkles", 13.5 * z, p.primary_ink))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if busy {
                            "Fetching Lyrics..."
                        } else {
                            "Fetch Lyrics & Metadata"
                        }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_track_metadata_ai(tid.clone(), false, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}
