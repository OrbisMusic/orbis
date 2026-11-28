use crate::assets::{icon_svg, render_spinner};
use crate::cover::render_cover_fill;
use crate::metadata_panel::{display_generator_label, meta_chip, meta_credit_pill, meta_stat_cell};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{ParsedLyrics, Track, TrackMetadata, format_clock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MetaActionHost { Modal, Detail }

pub(crate) fn render_track_meta_actions(
    app: &OrbisApp,
    tr: &Track,
    host: MetaActionHost,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let busy = app.engine_ui.meta.busy_tracks.contains(&tr.id);
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);
    let has_lyrics = app.track_parsed_lyrics(&tr.id).is_some();
    let can_apply_tag = meta.and_then(|m| m.genre.as_deref()).is_some_and(|g| !g.trim().is_empty() && g != tr.genre);
    let (tid_gen, tid_apply, tid_kar) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
    let (pfx, h, primary) = match host {
        MetaActionHost::Modal => ("tr-meta", 34.0, true),
        MetaActionHost::Detail => ("trd", 32.0, false),
    };
    let fg = if primary { p.primary_ink } else { p.accent };

    div()
        .flex().flex_wrap().items_center().gap(p.px(8.0))
        .child(
            div()
                .id(SharedString::from(format!("{pfx}-ai-gen")))
                .h(p.px(h)).px(p.px(13.5)).rounded(p.r(999.0))
                .bg(if primary { p.primary_btn } else { p.badge_bg })
                .when(!primary, |el| el.border(p.bw()).border_color(p.badge_border))
                .text_color(fg)
                .flex().items_center().gap(p.px(6.0)).cursor_pointer()
                .hover(move |s| if primary { s.opacity(0.9) } else { s.border_color(p.accent) })
                .child(if busy { render_spinner(13.0, anim_secs, Rgba { a: 0.30, ..fg }, fg) } else { icon_svg("sparkles", 13.0 * p.m.zoom, fg).into_any_element() })
                .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).child(if busy { "Generating..." } else if meta.is_some() { "Regenerate with AI" } else { "Generate Metadata & Lyrics" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_track_metadata_ai(tid_gen.clone(), false, cx);
                    cx.notify();
                })),
        )
        .when(has_lyrics, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{pfx}-karaoke")))
                    .h(p.px(h)).px(p.px(13.5)).rounded(p.r(999.0))
                    .bg(if primary { p.badge_bg } else { p.canvas })
                    .border(p.bw()).border_color(if primary { p.badge_border } else { p.edge })
                    .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("mic-vocal", 13.0 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(if primary { p.accent } else { p.ink }).child("Play Karaoke"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.current_track().is_some_and(|c| c.id == tid_kar) {
                            this.play_track_in_album(&tid_kar);
                        } else if !this.is_playing() {
                            this.toggle_play();
                        }
                        if host == MetaActionHost::Modal { this.close_modal(); }
                        this.karaoke_open = true;
                        cx.notify();
                    })),
            )
        })
        .when(can_apply_tag, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{pfx}-apply-tag")))
                    .h(p.px(h)).px(p.px(12.5)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                    .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("tag", 12.5 * p.m.zoom, p.ink))
                    .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child("Apply Genre Tag"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_track_metadata_tags(&tid_apply);
                        cx.notify();
                    })),
            )
        })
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
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let meta = app.engine_ui.meta.track_meta.get(track_id).cloned();
    let parsed_lyrics = app.track_parsed_lyrics(track_id);
    let spec = format!("{} · {}-bit / {:.1} kHz · {}", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0, format_clock(tr.duration));

    let header = div()
        .flex().items_center().gap(p.px(14.0))
        .child(div().size(p.px(64.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 30.0, p.r(10.0))))
        .child(
            div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(3.0))
                .child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tr.title.clone()))
                .child(div().text_size(p.text(12.8)).text_color(p.subtle).truncate().child(format!("{} · {}", tr.artist, tr.album)))
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(spec)),
        );

    let actions = render_track_meta_actions(app, &tr, MetaActionHost::Modal, p, cx);

    let details = match meta {
        Some(ref m) => render_rich_details(m, p, cx),
        None => render_empty_prompt(&tr, busy, anim_secs, p),
    };
    let lyrics_card = parsed_lyrics.map(|(src, parsed)| render_lyrics_preview(parsed, src, p));

    let body = div()
        .w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(14.0))
        .child(header)
        .child(actions)
        .child(details)
        .when_some(lyrics_card, |el, card| el.child(card))
        .into_any_element();
    ("Track Metadata & Lyrics".into(), body)
}

pub(crate) fn render_empty_prompt(tr: &Track, busy: bool, anim_secs: f32, p: Palette) -> AnyElement {
    div()
        .w_full().min_w(p.px(0.0)).p(p.px(14.0)).rounded(p.r(11.0)).bg(p.canvas).border(p.bw()).border_color(if busy { p.accent } else { p.edge })
        .flex().flex_col().gap(p.px(6.0))
        .child(
            div().w_full().min_w(p.px(0.0)).flex().items_center().gap(p.px(8.0))
                .when(busy, |el| el.child(div().flex_shrink_0().child(render_spinner(14.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(if busy { "Analyzing track metadata and fetching synced lyrics..." } else { "No AI metadata generated yet" })),
        )
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.subtle).child(format!(
            "Click \"Generate Metadata & Lyrics\" to enrich \"{}\" with BPM, musical key, instrumentation, composers, producers, sonic profile, liner notes, and synced karaoke lyrics.",
            tr.title
        )))
        .into_any_element()
}

pub(crate) fn render_rich_details(m: &TrackMetadata, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let mut stats: Vec<AnyElement> = Vec::new();
    if let Some(bpm) = m.bpm { stats.push(meta_stat_cell("TEMPO", format!("{bpm:.0} BPM"), 108.0, p)); }
    if let Some(ref key) = m.musical_key && !key.trim().is_empty() { stats.push(meta_stat_cell("MUSICAL KEY", key.clone(), 108.0, p)); }
    if let Some(en) = m.energy { stats.push(meta_stat_cell("ENERGY", format!("{en}%"), 108.0, p)); }
    if let Some(yr) = m.release_year { stats.push(meta_stat_cell("YEAR", yr.to_string(), 108.0, p)); }
    if let Some(ref lang) = m.language && !lang.trim().is_empty() { stats.push(meta_stat_cell("LANGUAGE", lang.clone(), 108.0, p)); }
    if m.is_instrumental { stats.push(meta_stat_cell("VOCALS", "Instrumental", 108.0, p)); }
    if let Some(n) = m.track_number {
        let disc = m.disc_number.filter(|&d| d > 1).map(|d| format!(" · Disc {d}")).unwrap_or_default();
        stats.push(meta_stat_cell("TRACK", format!("#{n}{disc}"), 108.0, p));
    }
    if let Some(ref ts) = m.time_signature && !ts.trim().is_empty() { stats.push(meta_stat_cell("METER", ts.clone(), 108.0, p)); }
    if let Some(ref isrc) = m.isrc && !isrc.trim().is_empty() { stats.push(meta_stat_cell("ISRC", isrc.clone(), 108.0, p)); }
    if let Some(ref orig) = m.original_artist && !orig.trim().is_empty() { stats.push(meta_stat_cell("ORIGINAL BY", orig.clone(), 108.0, p)); }

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(ref g) = m.genre && !g.trim().is_empty() { chips.push(meta_chip(g.clone(), true, p)); }
    for sg in &m.subgenres { chips.push(meta_chip(sg.clone(), true, p)); }
    for mood in &m.moods { chips.push(meta_chip(mood.clone(), false, p)); }
    for theme in &m.lyrical_themes { chips.push(meta_chip(theme.clone(), false, p)); }

    let mut credits: Vec<AnyElement> = Vec::new();
    for c in &m.composers { credits.push(meta_credit_pill(credits.len(), "COMPOSER", c, None, p, cx)); }
    for l in &m.lyricists { credits.push(meta_credit_pill(credits.len(), "LYRICIST", l, None, p, cx)); }
    for pr in &m.producers { credits.push(meta_credit_pill(credits.len(), "PRODUCER", pr, None, p, cx)); }
    for pf in &m.performers { credits.push(meta_credit_pill(credits.len(), &pf.role.to_uppercase(), &pf.name, pf.instrument.as_deref(), p, cx)); }
    for f in &m.featured_artists { credits.push(meta_credit_pill(credits.len(), "FEATURING", f, None, p, cx)); }
    for a in &m.arrangers { credits.push(meta_credit_pill(credits.len(), "ARRANGER", a, None, p, cx)); }

    div()
        .w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(12.0))
        .when(!stats.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(8.0)).children(stats)))
        .when(!chips.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(chips)))
        .when(!m.sonic_profile.trim().is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().gap(p.px(4.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("SONIC PROFILE"))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.ink).child(m.sonic_profile.clone())),
            )
        })
        .when(!m.liner_notes.trim().is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().gap(p.px(4.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("LINER NOTES"))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(19.0)).text_color(p.subtle).child(m.liner_notes.clone())),
            )
        })
        .when(!m.instrumentation.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("INSTRUMENTATION"))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(m.instrumentation.iter().map(|i| meta_chip(i.clone(), false, p)))),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("CREDITS & PERFORMERS"))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(10.8)).text_color(p.muted).child(match m.online_source.as_deref() {
            Some(src) => format!("Source: {} · verified via {src}", display_generator_label(&m.generated_by)),
            None => format!("Source: {}", display_generator_label(&m.generated_by)),
        }))
        .into_any_element()
}

pub(crate) fn render_lyrics_preview(parsed: &ParsedLyrics, source: &str, p: Palette) -> AnyElement {
    let preview: Vec<AnyElement> = parsed.lines.iter().take(10).map(|l| {
        div().w_full().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(p.subtle).child(l.text.clone()).into_any_element()
    }).collect();
    let badge = if parsed.synced { format!("{source} · Synced Karaoke") } else { source.to_string() };
    div()
        .w_full().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.badge_border)
        .flex().flex_col().gap(p.px(6.0))
        .child(
            div().w_full().min_w(p.px(0.0)).flex().flex_wrap().items_center().justify_between().gap(p.px(6.0))
                .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("LYRICS"))
                .child(div().text_size(p.text(10.6)).text_color(p.muted).child(badge)),
        )
        .child(div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(3.0)).children(preview))
        .when(parsed.lines.len() > 10, |el| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(11.0)).text_color(p.muted).child(format!("+{} more lines — open Karaoke mode to sing along", parsed.lines.len() - 10)))
        })
        .into_any_element()
}
