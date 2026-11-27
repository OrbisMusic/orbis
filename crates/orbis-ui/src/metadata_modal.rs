use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{Track, TrackMetadata, format_clock, parse_lrc};

fn pill(text: impl Into<SharedString>, accent: bool, p: Palette) -> AnyElement {
    div()
        .px(px(9.0)).py(px(3.5)).rounded(px(999.0))
        .bg(if accent { p.badge_bg } else { p.canvas })
        .border_1().border_color(if accent { p.badge_border } else { p.edge })
        .text_size(px(11.0)).font_weight(FontWeight::MEDIUM)
        .text_color(if accent { p.accent } else { p.subtle })
        .child(text.into())
        .into_any_element()
}

fn stat_box(label: &'static str, value: String, p: Palette) -> AnyElement {
    div()
        .min_w(px(108.0)).flex_1().px(px(11.0)).py(px(8.0)).rounded(px(9.0))
        .bg(p.canvas).border_1().border_color(p.edge)
        .flex().flex_col().gap(px(2.0))
        .child(div().text_size(px(9.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label))
        .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(value))
        .into_any_element()
}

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
    let lyrics = app.track_lyrics(track_id);
    let has_lyrics = lyrics.is_some();

    let (tid_gen, tid_apply, tid_kar) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
    let spec = format!("{} · {}-bit / {:.1} kHz · {}", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0, format_clock(tr.duration));

    let header = div()
        .flex().items_center().gap(px(14.0))
        .child(div().size(px(64.0)).rounded(px(10.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 30.0, 10.0)))
        .child(
            div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(3.0))
                .child(div().text_size(px(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tr.title.clone()))
                .child(div().text_size(px(12.8)).text_color(p.subtle).truncate().child(format!("{} · {}", tr.artist, tr.album)))
                .child(div().text_size(px(11.4)).text_color(p.muted).child(spec)),
        );

    let can_apply_tag = meta.as_ref().and_then(|m| m.genre.as_deref()).is_some_and(|g| !g.trim().is_empty() && g != tr.genre);
    let actions = div()
        .flex().flex_wrap().items_center().gap(px(8.0))
        .child(
            div()
                .id("tr-meta-ai-gen")
                .h(px(34.0)).px(px(14.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                .child(icon_svg("sparkles", 13.0, p.primary_ink))
                .child(div().text_size(px(12.4)).font_weight(FontWeight::SEMIBOLD).child(if busy { "Generating..." } else if meta.is_some() { "Regenerate with AI" } else { "Generate Metadata & Lyrics" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_track_metadata_ai(tid_gen.clone(), false, cx);
                    cx.notify();
                })),
        )
        .when(has_lyrics, |el| {
            el.child(
                div()
                    .id("tr-meta-open-karaoke")
                    .h(px(34.0)).px(px(14.0)).rounded(px(999.0)).bg(p.badge_bg).border_1().border_color(p.badge_border)
                    .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("mic-vocal", 13.0, p.accent))
                    .child(div().text_size(px(12.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("Play Karaoke"))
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
                    .h(px(34.0)).px(px(13.0)).rounded(px(999.0)).bg(p.canvas).border_1().border_color(p.edge)
                    .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("tag", 12.5, p.ink))
                    .child(div().text_size(px(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child("Apply Genre Tag"))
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

    let lyrics_card = lyrics.map(|(raw, src)| render_lyrics_preview(&raw, &src, p));

    let body = div()
        .flex().flex_col().gap(px(14.0))
        .child(header)
        .child(actions)
        .child(details)
        .when_some(lyrics_card, |el, card| el.child(card))
        .into_any_element();
    ("Track Metadata & Lyrics".into(), body)
}

fn render_empty_prompt(tr: &Track, busy: bool, p: Palette) -> AnyElement {
    div()
        .p(px(14.0)).rounded(px(11.0)).bg(p.canvas).border_1().border_color(p.edge)
        .flex().flex_col().gap(px(6.0))
        .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(if busy { "Analyzing track metadata and fetching synced lyrics..." } else { "No AI metadata generated yet" }))
        .child(div().text_size(px(12.0)).text_color(p.subtle).child(format!(
            "Click \"Generate Metadata & Lyrics\" to enrich \"{}\" with BPM, musical key, instrumentation, composers, producers, sonic profile, liner notes, and synced karaoke lyrics.",
            tr.title
        )))
        .into_any_element()
}

fn render_rich_details(m: &TrackMetadata, p: Palette) -> AnyElement {
    let mut stats: Vec<AnyElement> = Vec::new();
    if let Some(bpm) = m.bpm { stats.push(stat_box("TEMPO", format!("{bpm:.0} BPM"), p)); }
    if let Some(ref key) = m.musical_key && !key.trim().is_empty() { stats.push(stat_box("MUSICAL KEY", key.clone(), p)); }
    if let Some(en) = m.energy { stats.push(stat_box("ENERGY", format!("{en}%"), p)); }
    if let Some(yr) = m.release_year { stats.push(stat_box("YEAR", yr.to_string(), p)); }
    if let Some(ref lang) = m.language && !lang.trim().is_empty() { stats.push(stat_box("LANGUAGE", lang.clone(), p)); }
    if m.is_instrumental { stats.push(stat_box("VOCALS", "Instrumental".into(), p)); }

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(ref g) = m.genre && !g.trim().is_empty() { chips.push(pill(g.clone(), true, p)); }
    for sg in &m.subgenres { chips.push(pill(sg.clone(), true, p)); }
    for mood in &m.moods { chips.push(pill(mood.clone(), false, p)); }

    let mut credits: Vec<AnyElement> = Vec::new();
    for c in &m.composers { credits.push(credit_badge("COMPOSER", c, None, p)); }
    for l in &m.lyricists { credits.push(credit_badge("LYRICIST", l, None, p)); }
    for pr in &m.producers { credits.push(credit_badge("PRODUCER", pr, None, p)); }
    for pf in &m.performers { credits.push(credit_badge(&pf.role.to_uppercase(), &pf.name, pf.instrument.as_deref(), p)); }

    div()
        .flex().flex_col().gap(px(12.0))
        .when(!stats.is_empty(), |el| el.child(div().flex().flex_wrap().gap(px(8.0)).children(stats)))
        .when(!chips.is_empty(), |el| el.child(div().flex().flex_wrap().gap(px(6.0)).children(chips)))
        .when(!m.sonic_profile.trim().is_empty(), |el| {
            el.child(
                div().p(px(12.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.edge)
                    .flex().flex_col().gap(px(4.0))
                    .child(div().text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("SONIC PROFILE"))
                    .child(div().text_size(px(12.4)).line_height(px(18.5)).text_color(p.ink).child(m.sonic_profile.clone())),
            )
        })
        .when(!m.liner_notes.trim().is_empty(), |el| {
            el.child(
                div().p(px(12.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.edge)
                    .flex().flex_col().gap(px(4.0))
                    .child(div().text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("LINER NOTES"))
                    .child(div().text_size(px(12.4)).line_height(px(19.0)).text_color(p.subtle).child(m.liner_notes.clone())),
            )
        })
        .when(!m.instrumentation.is_empty(), |el| {
            el.child(
                div().flex().flex_col().gap(px(6.0))
                    .child(div().text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("INSTRUMENTATION"))
                    .child(div().flex().flex_wrap().gap(px(6.0)).children(m.instrumentation.iter().map(|i| pill(i.clone(), false, p)))),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div().flex().flex_col().gap(px(6.0))
                    .child(div().text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("CREDITS & PERFORMERS"))
                    .child(div().flex().flex_wrap().gap(px(6.0)).children(credits)),
            )
        })
        .child(div().text_size(px(10.8)).text_color(p.muted).child(format!("Source: {}", m.generated_by)))
        .into_any_element()
}

fn credit_badge(role: &str, name: &str, inst: Option<&str>, p: Palette) -> AnyElement {
    let label = match inst.map(str::trim).filter(|s| !s.is_empty()) {
        Some(i) => format!("{name} ({i})"),
        None => name.to_string(),
    };
    div()
        .px(px(9.0)).py(px(4.0)).rounded(px(999.0)).bg(p.canvas).border_1().border_color(p.edge)
        .flex().items_center().gap(px(5.0))
        .child(div().text_size(px(9.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(role.to_string()))
        .child(div().text_size(px(11.4)).text_color(p.ink).child(label))
        .into_any_element()
}

fn render_lyrics_preview(raw: &str, source: &str, p: Palette) -> AnyElement {
    let parsed = parse_lrc(raw);
    let preview: Vec<AnyElement> = parsed.lines.iter().take(10).map(|l| {
        div().text_size(px(12.2)).text_color(p.subtle).child(l.text.clone()).into_any_element()
    }).collect();
    let badge = if parsed.synced { format!("{source} · Synced Karaoke") } else { source.to_string() };
    div()
        .p(px(12.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.badge_border)
        .flex().flex_col().gap(px(6.0))
        .child(
            div().flex().items_center().justify_between()
                .child(div().text_size(px(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("LYRICS"))
                .child(div().text_size(px(10.6)).text_color(p.muted).child(badge)),
        )
        .child(div().flex().flex_col().gap(px(3.0)).children(preview))
        .when(parsed.lines.len() > 10, |el| {
            el.child(div().text_size(px(11.0)).text_color(p.muted).child(format!("+{} more lines — open Karaoke mode to sing along", parsed.lines.len() - 10)))
        })
        .into_any_element()
}
