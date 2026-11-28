use super::{meta_chip, meta_credit_pill, meta_stat_cell};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::AlbumMetadata;

pub(super) fn dossier_specs(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    let mut specs: Vec<AnyElement> = Vec::new();
    if let Some(v) = m.release_date.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell("RELEASED", v.to_string(), 148.0, p));
    }
    if let Some(v) = m.record_label.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell("RECORD LABEL", v.to_string(), 148.0, p));
    }
    if let Some(v) = m.catalog_number.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell("CATALOG NO.", v.to_string(), 148.0, p));
    }
    if let Some(v) = m.country.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell("COUNTRY", v.to_string(), 148.0, p));
    }
    if let Some(v) = m
        .recording_studio
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        specs.push(meta_stat_cell("STUDIO", v.to_string(), 148.0, p));
    }
    if let Some(v) = m.edition_notes.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell("EDITION", v.to_string(), 148.0, p));
    }
    specs
}

pub(super) fn dossier_tag_chips(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    let mut tag_chips: Vec<AnyElement> = Vec::new();
    for g in &m.genres {
        tag_chips.push(meta_chip(g.clone(), true, p));
    }
    for s in &m.styles {
        tag_chips.push(meta_chip(s.clone(), false, p));
    }
    for mood in &m.moods {
        tag_chips.push(meta_chip(mood.clone(), false, p));
    }
    tag_chips
}

pub(super) fn dossier_credits(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    let mut credits: Vec<AnyElement> = Vec::new();
    for prod in &m.producers {
        credits.push(meta_credit_pill("PRODUCER", prod, None, p));
    }
    for eng in &m.engineers {
        credits.push(meta_credit_pill("ENGINEER", eng, None, p));
    }
    for per in &m.personnel {
        credits.push(meta_credit_pill(
            &per.role.to_uppercase(),
            &per.name,
            per.instrument.as_deref(),
            p,
        ));
    }
    credits
}

pub(super) fn dossier_highlights(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    let highlights: Vec<AnyElement> = m
        .highlights
        .iter()
        .map(|h| {
            div()
                .flex()
                .items_start()
                .gap(p.px(8.0))
                .child(
                    div()
                        .mt(p.px(6.0))
                        .size(p.px(5.0))
                        .rounded(p.r(999.0))
                        .bg(p.accent)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(p.text(12.6))
                        .text_color(p.subtle)
                        .child(h.clone()),
                )
                .into_any_element()
        })
        .collect();
    highlights
}

pub(super) fn dossier_similar(
    m: &AlbumMetadata,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let similar: Vec<AnyElement> = m
        .similar_artists
        .iter()
        .enumerate()
        .map(|(i, artist)| {
            let q = artist.clone();
            div()
                .id(("alb-sim-art", i))
                .px(p.px(10.0))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(11.6))
                .text_color(p.ink)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.input_text = q.clone();
                    this.refresh_search();
                    this.modal = Some(ModalKind::Search);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    similar
}
