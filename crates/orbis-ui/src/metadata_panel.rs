use crate::assets::{icon_svg, render_spinner};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{AlbumMetadata, MatchConfidence};

/// What the dossier header may claim about where its facts came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DossierBadge {
    /// Matched to a catalog release; `source` is the catalog's display name.
    Verified { confidence: MatchConfidence, source: String },
    /// Matched through the release the AI recognised: a catalog record, but not a verified match.
    AiAssisted { source: String },
    /// No catalog match: facts are from tags or AI, each chip says which.
    Unmatched,
    /// Saved before sources were recorded; must be fetched again to verify.
    Unknown,
}

pub(crate) fn dossier_badge(m: &AlbumMetadata) -> DossierBadge {
    if m.field_sources.is_empty() && m.match_confidence.is_none() {
        return DossierBadge::Unknown;
    }
    let source = m.online_source.clone().unwrap_or_default();
    match m.match_confidence {
        Some(MatchConfidence::AiAssisted) => DossierBadge::AiAssisted { source },
        Some(confidence) => DossierBadge::Verified { confidence, source },
        None => DossierBadge::Unmatched,
    }
}

/// Small chip naming where a fact came from; AI guesses look different from verified sources.
pub(crate) fn source_chip(src: &str, loc: orbis_types::LocaleId, p: Palette) -> AnyElement {
    let key = match src {
        "tags" => "meta.src_tags",
        "musicbrainz" => "meta.src_musicbrainz",
        "itunes" => "meta.src_itunes",
        "acoustid" => "meta.src_acoustid",
        "user" => "meta.src_user",
        "measured" => "meta.src_measured",
        _ => "meta.src_ai",
    };
    let verified = orbis_types::is_verified_source(src);
    div()
        .flex_shrink_0()
        .px(p.px(5.5))
        .py(p.px(1.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if verified { p.badge_border } else { p.edge })
        .bg(if verified { p.badge_bg } else { p.canvas })
        .text_size(p.text(9.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if verified { p.accent } else { p.muted })
        .when(!verified, |el| el.italic())
        .child(t(loc, key))
        .into_any_element()
}

/// A stat cell whose label carries the fact's source chip.
fn fact_cell(label: &'static str, value: String, src: Option<&str>, loc: orbis_types::LocaleId, p: Palette) -> AnyElement {
    div()
        .min_w(p.px(148.0))
        .max_w_full()
        .flex_1()
        .overflow_hidden()
        .px(p.px(11.0))
        .py(p.px(8.5))
        .rounded(p.r(9.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .child(div().text_size(p.text(9.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label))
                .when_some(src.map(str::to_string), |el, s| el.child(source_chip(&s, loc, p))),
        )
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(value))
        .into_any_element()
}

/// A section title with the section's source chip.
fn section_title(label: &'static str, src: Option<&str>, loc: orbis_types::LocaleId, p: Palette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label))
        .when_some(src.map(str::to_string), |el, s| el.child(source_chip(&s, loc, p)))
        .into_any_element()
}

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
        .flex_shrink_0()
        .max_w_full()
        .overflow_hidden()
        .px(p.px(9.0))
        .py(p.px(3.5))
        .rounded(p.r(999.0))
        .bg(if accent { p.badge_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if accent { p.badge_border } else { p.edge })
        .text_size(p.text(11.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if accent { p.accent } else { p.subtle })
        .truncate()
        .child(label.into())
        .into_any_element()
}

pub(crate) fn meta_stat_cell(label: &'static str, value: impl Into<SharedString>, min_w: f32, p: Palette) -> AnyElement {
    div()
        .min_w(p.px(min_w))
        .max_w_full()
        .flex_1()
        .overflow_hidden()
        .px(p.px(11.0))
        .py(p.px(8.5))
        .rounded(p.r(9.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(2.0))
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
        .flex_shrink_0()
        .max_w_full()
        .overflow_hidden()
        .px(p.px(9.5))
        .py(p.px(4.5))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(5.5))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(div().flex_shrink_0().whitespace_nowrap().text_size(p.text(9.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(role.to_string()))
        .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(11.5)).text_color(p.ink).child(right))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_credit_lens(&person);
            cx.notify();
        }))
        .into_any_element()
}

/// Renders the rich AI-generated Album Metadata Dossier card inside Album Detail.
pub fn render_album_metadata_section(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> Option<AnyElement> {
    let busy = app.engine_ui.meta.busy_albums.contains(cluster_key);
    let meta = app.engine_ui.meta.album_meta.get(cluster_key);
    if !busy && meta.is_none() {
        return None;
    }
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ck_regen = cluster_key.to_string();
    let loc = app.session.locale;

    if let Some(m) = meta {
        return Some(render_dossier_card(m, busy, anim_secs, ck_regen, loc, p, cx));
    }

    Some(
        div()
            .w_full()
            .min_w(p.px(0.0))
            .p(p.px(16.0))
            .rounded(p.r(12.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.accent)
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(div().flex_shrink_0().child(render_spinner(15.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent)))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .text_size(p.text(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(t(loc, "meta.generating_album")),
            )
            .into_any_element(),
    )
}

fn render_dossier_card(
    m: &AlbumMetadata,
    busy: bool,
    anim_secs: f32,
    ck_regen: String,
    loc: orbis_types::LocaleId,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let ck_pick = ck_regen.clone();
    let mut specs: Vec<AnyElement> = Vec::new();
    if let Some(v) = m.release_date.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.released"), v.to_string(), m.source_of("release_date"), loc, p));
    }
    if let Some(v) = m.record_label.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.record_label"), v.to_string(), m.source_of("record_label"), loc, p));
    }
    if let Some(v) = m.catalog_number.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.catalog_no"), v.to_string(), m.source_of("catalog_number"), loc, p));
    }
    if let Some(v) = m.country.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.country"), v.to_string(), m.source_of("country"), loc, p));
    }
    if let Some(v) = m.recording_studio.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.studio"), v.to_string(), m.source_of("recording_studio"), loc, p));
    }
    if let Some(v) = m.edition_notes.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell(t(loc, "meta.edition"), v.to_string(), 148.0, p));
    }
    if let Some(v) = m.release_type.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.type"), v.to_string(), m.source_of("release_type"), loc, p));
    }
    if let Some(v) = m.recording_period.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.recorded"), v.to_string(), m.source_of("recording_period"), loc, p));
    }
    if let Some(n) = m.total_tracks {
        let discs = m.total_discs.filter(|&d| d > 1).map(|d| format!(" · {}", tf(loc, "meta.discs", &[("n", &d.to_string())]))).unwrap_or_default();
        specs.push(fact_cell(t(loc, "meta.tracks"), format!("{n}{discs}"), m.source_of("total_tracks"), loc, p));
    }
    if let Some(v) = m.barcode.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.barcode"), v.to_string(), m.source_of("barcode"), loc, p));
    }
    if let Some(v) = m.copyright.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.copyright"), v.to_string(), m.source_of("copyright"), loc, p));
    }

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
    for a in m.awards.iter().chain(&m.chart_peaks) {
        tag_chips.push(meta_chip(a.clone(), true, p));
    }
    // Awards and chart peaks are the facts most often guessed: say so when no catalog backs them.
    let awards_src = m.source_of("awards").or_else(|| m.source_of("chart_peaks")).filter(|_| !(m.awards.is_empty() && m.chart_peaks.is_empty()));
    let personnel_src = m.source_of("personnel").or_else(|| m.source_of("producers"));

    let mut credits: Vec<AnyElement> = Vec::new();
    for prod in &m.producers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_producer"), prod, None, p, cx));
    }
    for eng in &m.engineers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_engineer"), eng, None, p, cx));
    }
    for per in &m.personnel {
        credits.push(meta_credit_pill(credits.len(), &per.role.to_uppercase(), &per.name, per.instrument.as_deref(), p, cx));
    }

    let multi_disc = m.tracklist.iter().any(|e| e.disc_number.is_some_and(|d| d > 1));
    let tracklist: Vec<AnyElement> = m
        .tracklist
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let n = e.track_number.map_or_else(|| (i + 1).to_string(), |n| n.to_string());
            let pos = match e.disc_number {
                Some(d) if multi_disc => format!("{d}-{n}"),
                _ => n,
            };
            let owned = !e.track_id.is_empty();
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .py(p.px(3.0))
                .child(div().w(p.px(34.0)).flex_shrink_0().text_size(p.text(11.6)).text_color(p.muted).child(pos))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(if owned { p.ink } else { p.muted }).child(e.title.clone()))
                .when(owned, |el| {
                    el.child(
                        div().flex_shrink_0().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.in_library")),
                    )
                })
                .into_any_element()
        })
        .collect();

    let highlights: Vec<AnyElement> = m
        .highlights
        .iter()
        .map(|h| {
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_start()
                .gap(p.px(8.0))
                .child(div().mt(p.px(6.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).line_height(p.px(18.5)).text_color(p.subtle).child(h.clone()))
                .into_any_element()
        })
        .collect();

    let similar: Vec<AnyElement> = m
        .similar_artists
        .iter()
        .enumerate()
        .map(|(i, artist)| {
            let q = artist.clone();
            div()
                .id(("alb-sim-art", i))
                .flex_shrink_0()
                .max_w_full()
                .truncate()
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
                    this.open_search(Some(q.clone()), cx);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .min_w(p.px(0.0))
        .overflow_hidden()
        .p(p.px(18.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .child(
                    div()
                        .min_w(p.px(0.0))
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(icon_svg("sparkles", 14.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.album_dossier")))
                        .child(
                            div()
                                .min_w(p.px(0.0))
                                .truncate()
                                .text_size(p.text(11.2))
                                .text_color(p.muted)
                                .child(format!("· {}", display_generator_label(&m.generated_by))),
                        )
                        .child(match dossier_badge(m) {
                            DossierBadge::Verified { confidence, source } => meta_chip(format!("✓ {} · {source}", t(loc, confidence.label_key())), true, p),
                            DossierBadge::AiAssisted { source } => meta_chip(format!("{} · {source}", t(loc, "meta.match_ai_assisted")), false, p),
                            DossierBadge::Unmatched => meta_chip(t(loc, "meta.unmatched"), false, p),
                            DossierBadge::Unknown => meta_chip(t(loc, "meta.sources_unknown"), false, p),
                        })
                        .when(m.pinned_release.is_some(), |el| el.child(meta_chip(format!("📌 {}", t(loc, "meta.pinned")), false, p))),
                )
                .child(
                    div()
                        .id("alb-meta-wrong-match")
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .hover(|s| s.opacity(0.8))
                        .child(t(loc, "meta.wrong_match"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_release_picker(ck_pick.clone(), cx);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-meta-regen")
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(if busy {
                            render_spinner(12.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent)
                        } else {
                            icon_svg("sparkles", 11.5 * p.m.zoom, p.accent).into_any_element()
                        })
                        .child(div().text_size(p.text(11.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(if busy {
                            t(loc, "meta.generating")
                        } else {
                            t(loc, "meta.regenerate")
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_album_metadata_ai(ck_regen.clone(), cx);
                            cx.notify();
                        })),
                ),
        )
        .when_some(m.canonical_title.clone().filter(|c| *c != m.album_title), |el, c| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.subtle).child(tf(loc, "meta.official_title", &[("title", &c)])))
        })
        .when(!m.review_summary.trim().is_empty(), |el| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(13.2)).line_height(p.px(20.5)).text_color(p.ink).child(m.review_summary.clone()))
        })
        .when_some(m.cultural_context.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, ctx| {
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
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.context")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(ctx)),
            )
        })
        .when(!specs.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(8.0)).children(specs)))
        .when(!tag_chips.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(6.0))
                    .children(tag_chips)
                    .when_some(awards_src.map(str::to_string), |el, s| el.child(source_chip(&s, loc, p))),
            )
        })
        .when_some(m.production_notes.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, notes| {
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
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.production")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(notes)),
            )
        })
        .when(!highlights.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.highlights")))
                    .children(highlights),
            )
        })
        .when(!tracklist.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.tracklist")))
                    .children(tracklist),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(section_title(t(loc, "meta.personnel"), personnel_src, loc, p))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .when(!similar.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.similar_artists")))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(similar)),
            )
        })
        .into_any_element()
}

/// Body of `ModalKind::ReleasePicker`: catalog candidates for an album, each pinnable.
pub fn render_release_picker_body(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let pinned = app.engine_ui.meta.album_meta.get(cluster_key).and_then(|m| m.pinned_release.clone());
    let state = app.engine_ui.meta.release_picker.as_ref().filter(|(ck, _)| ck == cluster_key).and_then(|(_, c)| c.as_ref());
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let mut body = div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0));
    if let Some(pin) = &pinned {
        let ck = cluster_key.to_string();
        body = body.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .pb(p.px(6.0))
                .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(12.0)).text_color(p.subtle).child(format!(
                    "📌 {} · {} {}",
                    t(loc, "meta.pinned"),
                    pin.source,
                    pin.id
                )))
                .child(
                    div()
                        .id("relpick-clear")
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_size(p.text(11.6))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .hover(|s| s.opacity(0.8))
                        .child(t(loc, "meta.clear_pin"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_release_pin(ck.clone(), None, cx);
                            cx.notify();
                        })),
                ),
        );
    }
    match state {
        None => {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .py(p.px(14.0))
                    .child(render_spinner(13.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))
                    .child(div().text_size(p.text(12.4)).text_color(p.subtle).child(t(loc, "meta.picker_loading"))),
            );
        }
        Some(list) if list.is_empty() => {
            body = body.child(div().py(p.px(14.0)).text_size(p.text(12.4)).text_color(p.muted).child(t(loc, "meta.picker_empty")));
        }
        Some(list) => {
            for (i, c) in list.iter().enumerate() {
                let source = if c.source == "iTunes" { "itunes" } else { "musicbrainz" };
                let is_pinned = pinned.as_ref().is_some_and(|pin| pin.source == source && pin.id == c.id);
                let details: Vec<String> = [
                    c.year.map(|y| y.to_string()),
                    c.track_count.map(|n| format!("{n} {}", t(loc, "meta.tracks").to_lowercase())),
                    c.label.clone(),
                    c.country.clone(),
                    c.format.clone(),
                ]
                .into_iter()
                .flatten()
                .collect();
                let (ck, pin) = (cluster_key.to_string(), orbis_types::PinnedRelease { source: source.into(), id: c.id.clone() });
                body = body.child(
                    div()
                        .id(("relpick", i))
                        .w_full()
                        .min_w(p.px(0.0))
                        .px(p.px(10.0))
                        .py(p.px(8.0))
                        .rounded(p.r(9.0))
                        .bg(if is_pinned { p.active_glass } else { p.canvas })
                        .border(p.bw())
                        .border_color(if is_pinned { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(p.text(12.8))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(format!("{} — {}", c.title, c.artist)),
                                )
                                .child(div().truncate().text_size(p.text(11.2)).text_color(p.muted).child(details.join(" · "))),
                        )
                        .child(meta_chip(c.source, false, p))
                        .child(
                            div()
                                .id(("relpick-pin", i))
                                .flex_shrink_0()
                                .h(p.px(28.0))
                                .px(p.px(11.0))
                                .rounded(p.r(999.0))
                                .bg(if is_pinned { p.canvas } else { p.primary_btn })
                                .text_color(if is_pinned { p.muted } else { p.primary_ink })
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(p.text(11.4))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(loc, if is_pinned { "meta.pinned" } else { "meta.pin_release" }))
                                .when(!is_pinned, |el| {
                                    el.on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_release_pin(ck.clone(), Some(pin.clone()), cx);
                                        cx.notify();
                                    }))
                                }),
                        ),
                );
            }
        }
    }
    (t(loc, "meta.pick_release_title").into(), body.into_any_element())
}

#[cfg(test)]
mod badge_tests {
    use super::{DossierBadge, dossier_badge};
    use orbis_types::{AlbumMetadata, MatchConfidence};

    #[test]
    fn dossier_badge_never_verifies_old_or_ai_only_records() {
        let old = AlbumMetadata { online_source: Some("iTunes".into()), ..Default::default() };
        assert_eq!(dossier_badge(&old), DossierBadge::Unknown, "pre-provenance records are not verified");
        let mut ai = AlbumMetadata::default();
        ai.field_sources.insert("awards".into(), "ai".into());
        assert_eq!(dossier_badge(&ai), DossierBadge::Unmatched);
        let mut v = AlbumMetadata { match_confidence: Some(MatchConfidence::Exact), online_source: Some("MusicBrainz".into()), ..Default::default() };
        v.field_sources.insert("record_label".into(), "musicbrainz".into());
        assert_eq!(dossier_badge(&v), DossierBadge::Verified { confidence: MatchConfidence::Exact, source: "MusicBrainz".into() });
        let mut ai_assisted =
            AlbumMetadata { match_confidence: Some(MatchConfidence::AiAssisted), online_source: Some("MusicBrainz".into()), ..Default::default() };
        ai_assisted.field_sources.insert("record_label".into(), "musicbrainz".into());
        assert_eq!(
            dossier_badge(&ai_assisted),
            DossierBadge::AiAssisted { source: "MusicBrainz".into() },
            "an AI-identified release is never shown as verified"
        );
        let mut tags_only = AlbumMetadata::default();
        tags_only.field_sources.insert("catalog_number".into(), "tags".into());
        assert_eq!(dossier_badge(&tags_only), DossierBadge::Unmatched, "no catalog match: not 'Verified' even with tag facts");
    }
}
