use crate::assets::{icon_svg, render_spinner};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::AlbumMetadata;

pub(crate) fn display_generator_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("AGY") {
        "Google Gemini".into()
    } else if let Some(rest) = trimmed.strip_prefix("AGY ") {
        format!("Google Gemini {rest}")
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn meta_chip(label: impl Into<SharedString>, accent: bool, p: Palette) -> AnyElement {
    div()
        .flex_shrink_0().max_w_full().overflow_hidden()
        .px(p.px(9.0)).py(p.px(3.5)).rounded(p.r(999.0))
        .bg(if accent { p.badge_bg } else { p.canvas })
        .border(p.bw()).border_color(if accent { p.badge_border } else { p.edge })
        .text_size(p.text(11.0)).font_weight(FontWeight::MEDIUM)
        .text_color(if accent { p.accent } else { p.subtle })
        .truncate()
        .child(label.into())
        .into_any_element()
}

pub(crate) fn meta_stat_cell(label: &'static str, value: impl Into<SharedString>, min_w: f32, p: Palette) -> AnyElement {
    div()
        .min_w(p.px(min_w)).max_w_full().flex_1().overflow_hidden()
        .px(p.px(11.0)).py(p.px(8.5)).rounded(p.r(9.0))
        .bg(p.canvas).border(p.bw()).border_color(p.edge)
        .flex().flex_col().gap(p.px(2.0))
        .child(div().text_size(p.text(9.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label))
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(value.into()))
        .into_any_element()
}

/// Credit pill that opens the Facet Lens for that person (credits table or track artist).
pub(crate) fn meta_credit_pill(idx: usize, role: &str, name: &str, instrument: Option<&str>, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let right = match instrument.map(str::trim).filter(|s| !s.is_empty()) {
        Some(inst) => format!("{name} ({inst})"),
        None => name.to_string(),
    };
    let person = name.trim().to_string();
    div()
        .id(("meta-credit", idx))
        .flex_shrink_0().max_w_full().overflow_hidden()
        .px(p.px(9.5)).py(p.px(4.5)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
        .flex().items_center().gap(p.px(5.5)).cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(div().flex_shrink_0().whitespace_nowrap().text_size(p.text(9.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(role.to_string()))
        .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(11.5)).text_color(p.ink).child(right))
        .on_click(cx.listener(move |this, _, _, cx| { this.open_credit_lens(&person); cx.notify(); }))
        .into_any_element()
}

/// Renders the rich AI-generated Album Metadata Dossier card inside Album Detail.
pub fn render_album_metadata_section(
    app: &OrbisApp,
    cluster_key: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let busy = app.engine_ui.meta.busy_albums.contains(cluster_key);
    let meta = app.engine_ui.meta.album_meta.get(cluster_key);
    if !busy && meta.is_none() {
        return None;
    }
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ck_regen = cluster_key.to_string();

    if let Some(m) = meta {
        return Some(render_dossier_card(m, busy, anim_secs, ck_regen, p, cx));
    }

    Some(
        div()
            .w_full().min_w(p.px(0.0)).p(p.px(16.0)).rounded(p.r(12.0)).bg(p.card).border(p.bw()).border_color(p.accent)
            .flex().items_center().gap(p.px(10.0))
            .child(div().flex_shrink_0().child(render_spinner(15.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent)))
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child("Generating detailed album dossier, credits & track lyrics..."))
            .into_any_element(),
    )
}

fn render_dossier_card(
    m: &AlbumMetadata,
    busy: bool,
    anim_secs: f32,
    ck_regen: String,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let mut specs: Vec<AnyElement> = Vec::new();
    if let Some(v) = m.release_date.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("RELEASED", v.to_string(), 148.0, p)); }
    if let Some(v) = m.record_label.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("RECORD LABEL", v.to_string(), 148.0, p)); }
    if let Some(v) = m.catalog_number.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("CATALOG NO.", v.to_string(), 148.0, p)); }
    if let Some(v) = m.country.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("COUNTRY", v.to_string(), 148.0, p)); }
    if let Some(v) = m.recording_studio.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("STUDIO", v.to_string(), 148.0, p)); }
    if let Some(v) = m.edition_notes.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("EDITION", v.to_string(), 148.0, p)); }
    if let Some(v) = m.release_type.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("TYPE", v.to_string(), 148.0, p)); }
    if let Some(v) = m.recording_period.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("RECORDED", v.to_string(), 148.0, p)); }
    if let Some(n) = m.total_tracks {
        let discs = m.total_discs.filter(|&d| d > 1).map(|d| format!(" · {d} discs")).unwrap_or_default();
        specs.push(meta_stat_cell("TRACKS", format!("{n}{discs}"), 148.0, p));
    }
    if let Some(v) = m.barcode.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("BARCODE", v.to_string(), 148.0, p)); }
    if let Some(v) = m.copyright.as_deref().filter(|s| !s.trim().is_empty()) { specs.push(meta_stat_cell("COPYRIGHT", v.to_string(), 148.0, p)); }

    let mut tag_chips: Vec<AnyElement> = Vec::new();
    for g in &m.genres { tag_chips.push(meta_chip(g.clone(), true, p)); }
    for s in &m.styles { tag_chips.push(meta_chip(s.clone(), false, p)); }
    for mood in &m.moods { tag_chips.push(meta_chip(mood.clone(), false, p)); }
    for a in m.awards.iter().chain(&m.chart_peaks) { tag_chips.push(meta_chip(a.clone(), true, p)); }

    let mut credits: Vec<AnyElement> = Vec::new();
    for prod in &m.producers { credits.push(meta_credit_pill(credits.len(), "PRODUCER", prod, None, p, cx)); }
    for eng in &m.engineers { credits.push(meta_credit_pill(credits.len(), "ENGINEER", eng, None, p, cx)); }
    for per in &m.personnel { credits.push(meta_credit_pill(credits.len(), &per.role.to_uppercase(), &per.name, per.instrument.as_deref(), p, cx)); }

    let multi_disc = m.tracklist.iter().any(|e| e.disc_number.is_some_and(|d| d > 1));
    let tracklist: Vec<AnyElement> = m.tracklist.iter().enumerate().map(|(i, e)| {
        let n = e.track_number.map_or_else(|| (i + 1).to_string(), |n| n.to_string());
        let pos = match e.disc_number { Some(d) if multi_disc => format!("{d}-{n}"), _ => n };
        let owned = !e.track_id.is_empty();
        div().w_full().min_w(p.px(0.0)).flex().items_center().gap(p.px(10.0)).py(p.px(3.0))
            .child(div().w(p.px(34.0)).flex_shrink_0().text_size(p.text(11.6)).text_color(p.muted).child(pos))
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(if owned { p.ink } else { p.muted }).child(e.title.clone()))
            .when(owned, |el| el.child(div().flex_shrink_0().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("IN LIBRARY")))
            .into_any_element()
    }).collect();

    let highlights: Vec<AnyElement> = m.highlights.iter().map(|h| {
        div().w_full().min_w(p.px(0.0)).flex().items_start().gap(p.px(8.0))
            .child(div().mt(p.px(6.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
            .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).line_height(p.px(18.5)).text_color(p.subtle).child(h.clone()))
            .into_any_element()
    }).collect();

    let similar: Vec<AnyElement> = m.similar_artists.iter().enumerate().map(|(i, artist)| {
        let q = artist.clone();
        div()
            .id(("alb-sim-art", i))
            .flex_shrink_0().max_w_full().truncate()
            .px(p.px(10.0)).py(p.px(4.5)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
            .text_size(p.text(11.6)).text_color(p.ink).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .child(artist.clone())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_search(Some(q.clone()), cx);
                cx.notify();
            }))
            .into_any_element()
    }).collect();

    div()
        .w_full().min_w(p.px(0.0)).overflow_hidden().p(p.px(18.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex().flex_col().gap(p.px(14.0))
        .child(
            div().w_full().min_w(p.px(0.0)).flex().flex_wrap().items_center().justify_between().gap(p.px(10.0))
                .child(
                    div().min_w(p.px(0.0)).flex().items_center().gap(p.px(8.0))
                        .child(icon_svg("sparkles", 14.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("ALBUM DOSSIER"))
                        .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(11.2)).text_color(p.muted).child(format!("· {}", display_generator_label(&m.generated_by))))
                        .when_some(m.online_source.clone(), |el, src| el.child(meta_chip(format!("✓ Verified · {src}"), true, p))),
                )
                .child(
                    div()
                        .id("alb-meta-regen")
                        .h(p.px(28.0)).px(p.px(11.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                        .flex().items_center().gap(p.px(5.0)).flex_shrink_0().cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(if busy { render_spinner(12.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent) } else { icon_svg("sparkles", 11.5 * p.m.zoom, p.accent).into_any_element() })
                        .child(div().text_size(p.text(11.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(if busy { "Generating..." } else { "Regenerate" }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_album_metadata_ai(ck_regen.clone(), cx);
                            cx.notify();
                        })),
                ),
        )
        .when_some(m.canonical_title.clone().filter(|c| *c != m.album_title), |el, c| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.subtle).child(format!("Official title: {c}")))
        })
        .when(!m.review_summary.trim().is_empty(), |el| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(13.2)).line_height(p.px(20.5)).text_color(p.ink).child(m.review_summary.clone()))
        })
        .when_some(m.cultural_context.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, ctx| {
            el.child(
                div().w_full().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().gap(p.px(4.0))
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("CONTEXT"))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(ctx)),
            )
        })
        .when(!specs.is_empty(), |el| {
            el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(8.0)).children(specs))
        })
        .when(!tag_chips.is_empty(), |el| {
            el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(tag_chips))
        })
        .when_some(m.production_notes.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, notes| {
            el.child(
                div().w_full().min_w(p.px(0.0)).p(p.px(12.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                    .flex().flex_col().gap(p.px(4.0))
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("PRODUCTION & MASTERING"))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(notes)),
            )
        })
        .when(!highlights.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("LISTENING HIGHLIGHTS"))
                    .children(highlights),
            )
        })
        .when(!tracklist.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(4.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("TRACKLIST"))
                    .children(tracklist),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(7.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("PERSONNEL & CREDITS"))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .when(!similar.is_empty(), |el| {
            el.child(
                div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(7.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("SIMILAR ARTISTS"))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(similar)),
            )
        })
        .into_any_element()
}
