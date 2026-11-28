use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{Track, format_clock};

mod details;
mod lyrics;

use details::render_rich_details;
use lyrics::render_lyrics_preview;

/// Renders `ModalKind::TrackMetadata(track_id)`: full track credits, musical specs, liner notes, and lyrics.
pub fn render_track_metadata_body(
    app: &OrbisApp,
    track_id: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let Some(tr) = app.track_by_id(track_id).cloned() else {
        return ("Track Metadata".into(), div().into_any_element());
    };
    let busy = app.engine_ui.meta.busy_tracks.contains(track_id);
    let meta = app.engine_ui.meta.track_meta.get(track_id).cloned();
    let parsed_lyrics = app.track_parsed_lyrics(track_id);
    let has_lyrics = parsed_lyrics.is_some();
    let z = p.m.zoom;

    let (tid_gen, tid_apply, tid_kar) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
    let spec = format!(
        "{} · {}-bit / {:.1} kHz · {}",
        tr.format,
        tr.bit_depth,
        f64::from(tr.sample_rate) / 1000.0,
        format_clock(tr.duration)
    );

    let header = div()
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .child(
            div()
                .size(p.px(64.0))
                .rounded(p.r(10.0))
                .overflow_hidden()
                .bg(p.card)
                .flex_shrink_0()
                .child(render_cover_fill(
                    tr.cover_path.as_deref(),
                    &tr.id,
                    30.0 * z,
                    f32::from(p.r(10.0)),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(
                    div()
                        .text_size(p.text(17.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(tr.title.clone()),
                )
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .text_color(p.subtle)
                        .truncate()
                        .child(format!("{} · {}", tr.artist, tr.album)),
                )
                .child(
                    div()
                        .text_size(p.text(11.4))
                        .text_color(p.muted)
                        .child(spec),
                ),
        );

    let can_apply_tag = meta
        .as_ref()
        .and_then(|m| m.genre.as_deref())
        .is_some_and(|g| !g.trim().is_empty() && g != tr.genre);
    let actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(8.0))
        .child(
            div()
                .id("tr-meta-ai-gen")
                .h(p.px(34.0))
                .px(p.px(14.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg("sparkles", 13.0 * z, p.primary_ink))
                .child(
                    div()
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if busy {
                            "Generating..."
                        } else if meta.is_some() {
                            "Regenerate with AI"
                        } else {
                            "Generate Metadata & Lyrics"
                        }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_track_metadata_ai(tid_gen.clone(), false, cx);
                    cx.notify();
                })),
        )
        .when(has_lyrics, |el| {
            el.child(
                div()
                    .id("tr-meta-open-karaoke")
                    .h(p.px(34.0))
                    .px(p.px(14.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("mic-vocal", 13.0 * z, p.accent))
                    .child(
                        div()
                            .text_size(p.text(12.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child("Play Karaoke"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let is_cur = this.current_track().is_some_and(|c| c.id == tid_kar);
                        if !is_cur {
                            this.start_track_from_shelf(&tid_kar);
                        } else if !this.is_playing() {
                            this.toggle_play();
                        }
                        this.close_modal();
                        this.karaoke_open = true;
                        cx.notify();
                    })),
            )
        })
        .when(can_apply_tag, |el| {
            el.child(
                div()
                    .id("tr-meta-apply-tag")
                    .h(p.px(34.0))
                    .px(p.px(13.0))
                    .rounded(p.r(999.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("tag", 12.5 * z, p.ink))
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child("Apply Genre Tag"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_track_metadata_tags(&tid_apply);
                        cx.notify();
                    })),
            )
        });

    let details = match meta {
        Some(ref m) => render_rich_details(m, p),
        None => render_empty_prompt(&tr, busy, p),
    };
    let lyrics_card = parsed_lyrics.map(|(src, parsed)| render_lyrics_preview(parsed, src, p));

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(header)
        .child(actions)
        .child(details)
        .when_some(lyrics_card, |el, card| el.child(card))
        .into_any_element();
    ("Track Metadata & Lyrics".into(), body)
}

fn render_empty_prompt(tr: &Track, busy: bool, p: Palette) -> AnyElement {
    div()
        .p(p.px(14.0)).rounded(p.r(11.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
        .flex().flex_col().gap(p.px(6.0))
        .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(if busy { "Analyzing track metadata and fetching synced lyrics..." } else { "No AI metadata generated yet" }))
        .child(div().text_size(p.text(12.0)).text_color(p.subtle).child(format!(
            "Click \"Generate Metadata & Lyrics\" to enrich \"{}\" with BPM, musical key, instrumentation, composers, producers, sonic profile, liner notes, and synced karaoke lyrics.",
            tr.title
        )))
        .into_any_element()
}
