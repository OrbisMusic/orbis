use crate::assets::render_spinner;
use crate::i18n::{t, tf};
use crate::metadata_panel::{display_generator_label, meta_chip, meta_credit_pill, meta_stat_cell};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, prelude::*};
use orbis_types::{LocaleId, ParsedLyrics, Track, TrackMetadata};

pub(crate) fn render_empty_prompt(tr: &Track, busy: bool, anim_secs: f32, loc: LocaleId, p: Palette) -> AnyElement {
    div()
        .w_full()
        .min_w(p.px(0.0))
        .p(p.px(14.0))
        .rounded(p.r(11.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if busy { p.accent } else { p.edge })
        .flex()
        .flex_col()
        .gap(p.px(6.0))
        .child(
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .when(busy, |el| el.child(div().flex_shrink_0().child(render_spinner(14.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(if busy {
                    t(loc, "meta.analyzing_track")
                } else {
                    t(loc, "meta.none_yet")
                })),
        )
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.subtle).child(tf(loc, "meta.empty_hint", &[("title", &tr.title)])))
        .into_any_element()
}

pub(crate) fn render_rich_details(m: &TrackMetadata, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let mut stats: Vec<AnyElement> = Vec::new();
    if let Some(bpm) = m.bpm {
        stats.push(meta_stat_cell(t(loc, "meta.tempo"), format!("{bpm:.0} BPM"), 108.0, p));
    }
    if let Some(ref key) = m.musical_key
        && !key.trim().is_empty()
    {
        stats.push(meta_stat_cell(t(loc, "meta.musical_key"), key.clone(), 108.0, p));
    }
    if let Some(en) = m.energy {
        stats.push(meta_stat_cell(t(loc, "meta.energy"), format!("{en}%"), 108.0, p));
    }
    if let Some(yr) = m.release_year {
        stats.push(meta_stat_cell(t(loc, "meta.year"), yr.to_string(), 108.0, p));
    }
    if let Some(ref lang) = m.language
        && !lang.trim().is_empty()
    {
        stats.push(meta_stat_cell(t(loc, "meta.language"), lang.clone(), 108.0, p));
    }
    if m.is_instrumental {
        stats.push(meta_stat_cell(t(loc, "meta.vocals"), t(loc, "meta.instrumental"), 108.0, p));
    }
    if let Some(n) = m.track_number {
        let disc = m.disc_number.filter(|&d| d > 1).map(|d| format!(" · {} {d}", t(loc, "meta.disc"))).unwrap_or_default();
        stats.push(meta_stat_cell(t(loc, "meta.track"), format!("#{n}{disc}"), 108.0, p));
    }
    if let Some(ref ts) = m.time_signature
        && !ts.trim().is_empty()
    {
        stats.push(meta_stat_cell(t(loc, "meta.meter"), ts.clone(), 108.0, p));
    }
    if let Some(ref isrc) = m.isrc
        && !isrc.trim().is_empty()
    {
        stats.push(meta_stat_cell("ISRC", isrc.clone(), 108.0, p));
    }
    if let Some(ref orig) = m.original_artist
        && !orig.trim().is_empty()
    {
        stats.push(meta_stat_cell(t(loc, "meta.original_by"), orig.clone(), 108.0, p));
    }

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(ref g) = m.genre
        && !g.trim().is_empty()
    {
        chips.push(meta_chip(g.clone(), true, p));
    }
    for sg in &m.subgenres {
        chips.push(meta_chip(sg.clone(), true, p));
    }
    for mood in &m.moods {
        chips.push(meta_chip(mood.clone(), false, p));
    }
    for theme in &m.lyrical_themes {
        chips.push(meta_chip(theme.clone(), false, p));
    }

    let mut credits: Vec<AnyElement> = Vec::new();
    for c in &m.composers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_composer"), c, None, p, cx));
    }
    for l in &m.lyricists {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_lyricist"), l, None, p, cx));
    }
    for pr in &m.producers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_producer"), pr, None, p, cx));
    }
    for pf in &m.performers {
        credits.push(meta_credit_pill(credits.len(), &pf.role.to_uppercase(), &pf.name, pf.instrument.as_deref(), p, cx));
    }
    for f in &m.featured_artists {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_featuring"), f, None, p, cx));
    }
    for a in &m.arrangers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_arranger"), a, None, p, cx));
    }

    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .when(!stats.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(8.0)).children(stats)))
        .when(!chips.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(chips)))
        .when(!m.sonic_profile.trim().is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.sonic_profile")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.ink).child(m.sonic_profile.clone())),
            )
        })
        .when(!m.liner_notes.trim().is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.liner_notes")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(19.0)).text_color(p.subtle).child(m.liner_notes.clone())),
            )
        })
        .when(!m.instrumentation.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.instrumentation")))
                    .child(
                        div()
                            .w_full()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_wrap()
                            .gap(p.px(6.0))
                            .children(m.instrumentation.iter().map(|i| meta_chip(i.clone(), false, p))),
                    ),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.credits_performers")))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(10.8)).text_color(p.muted).child(
            match m.online_source.as_deref().filter(|_| m.match_confidence.is_some_and(|c| c != orbis_types::MatchConfidence::AiAssisted)) {
                Some(src) => tf(loc, "meta.source_verified", &[("by", &display_generator_label(&m.generated_by)), ("src", src)]),
                None => tf(loc, "meta.source", &[("by", &display_generator_label(&m.generated_by))]),
            },
        ))
        .into_any_element()
}

pub(crate) fn render_lyrics_preview(parsed: &ParsedLyrics, source: &str, loc: LocaleId, p: Palette) -> AnyElement {
    let preview: Vec<AnyElement> = parsed
        .lines
        .iter()
        .take(10)
        .map(|l| div().w_full().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(p.subtle).child(l.text.clone()).into_any_element())
        .collect();
    let badge = if parsed.synced { format!("{source} · {}", t(loc, "meta.synced_karaoke")) } else { source.to_string() };
    div()
        .w_full()
        .min_w(p.px(0.0))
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
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.lyrics")))
                .child(div().text_size(p.text(10.6)).text_color(p.muted).child(badge)),
        )
        .child(div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(3.0)).children(preview))
        .when(parsed.lines.len() > 10, |el| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(11.0)).text_color(p.muted).child(tf(
                loc,
                "meta.more_lines",
                &[("n", &(parsed.lines.len() - 10).to_string())],
            )))
        })
        .into_any_element()
}
