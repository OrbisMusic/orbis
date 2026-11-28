use crate::metadata_panel::{meta_chip, meta_credit_pill, meta_stat_cell};
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};
use orbis_types::TrackMetadata;

pub(super) fn render_rich_details(m: &TrackMetadata, p: Palette) -> AnyElement {
    let mut stats: Vec<AnyElement> = Vec::new();
    if let Some(bpm) = m.bpm {
        stats.push(meta_stat_cell("TEMPO", format!("{bpm:.0} BPM"), 108.0, p));
    }
    if let Some(ref key) = m.musical_key
        && !key.trim().is_empty()
    {
        stats.push(meta_stat_cell("MUSICAL KEY", key.clone(), 108.0, p));
    }
    if let Some(en) = m.energy {
        stats.push(meta_stat_cell("ENERGY", format!("{en}%"), 108.0, p));
    }
    if let Some(yr) = m.release_year {
        stats.push(meta_stat_cell("YEAR", yr.to_string(), 108.0, p));
    }
    if let Some(ref lang) = m.language
        && !lang.trim().is_empty()
    {
        stats.push(meta_stat_cell("LANGUAGE", lang.clone(), 108.0, p));
    }
    if m.is_instrumental {
        stats.push(meta_stat_cell("VOCALS", "Instrumental", 108.0, p));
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

    let mut credits: Vec<AnyElement> = Vec::new();
    for c in &m.composers {
        credits.push(meta_credit_pill("COMPOSER", c, None, p));
    }
    for l in &m.lyricists {
        credits.push(meta_credit_pill("LYRICIST", l, None, p));
    }
    for pr in &m.producers {
        credits.push(meta_credit_pill("PRODUCER", pr, None, p));
    }
    for pf in &m.performers {
        credits.push(meta_credit_pill(
            &pf.role.to_uppercase(),
            &pf.name,
            pf.instrument.as_deref(),
            p,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .when(!stats.is_empty(), |el| {
            el.child(div().flex().flex_wrap().gap(p.px(8.0)).children(stats))
        })
        .when(!chips.is_empty(), |el| {
            el.child(div().flex().flex_wrap().gap(p.px(6.0)).children(chips))
        })
        .when(!m.sonic_profile.trim().is_empty(), |el| {
            el.child(
                div()
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(
                        div()
                            .text_size(p.text(10.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child("SONIC PROFILE"),
                    )
                    .child(
                        div()
                            .text_size(p.text(12.4))
                            .line_height(p.text(18.5))
                            .text_color(p.ink)
                            .child(m.sonic_profile.clone()),
                    ),
            )
        })
        .when(!m.liner_notes.trim().is_empty(), |el| {
            el.child(
                div()
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(
                        div()
                            .text_size(p.text(10.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("LINER NOTES"),
                    )
                    .child(
                        div()
                            .text_size(p.text(12.4))
                            .line_height(p.text(19.0))
                            .text_color(p.subtle)
                            .child(m.liner_notes.clone()),
                    ),
            )
        })
        .when(!m.instrumentation.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(
                        div()
                            .text_size(p.text(10.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("INSTRUMENTATION"),
                    )
                    .child(
                        div().flex().flex_wrap().gap(p.px(6.0)).children(
                            m.instrumentation
                                .iter()
                                .map(|i| meta_chip(i.clone(), false, p)),
                        ),
                    ),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(
                        div()
                            .text_size(p.text(10.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("CREDITS & PERFORMERS"),
                    )
                    .child(div().flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .child(
            div()
                .text_size(p.text(10.8))
                .text_color(p.muted)
                .child(format!("Source: {}", m.generated_by)),
        )
        .into_any_element()
}
