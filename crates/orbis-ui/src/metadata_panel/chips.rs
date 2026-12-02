use super::*;
use crate::region_views::Dirty;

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
pub(super) fn fact_cell(label: &'static str, value: String, src: Option<&str>, loc: orbis_types::LocaleId, p: Palette) -> AnyElement {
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
pub(super) fn section_title(label: &'static str, src: Option<&str>, loc: orbis_types::LocaleId, p: Palette) -> AnyElement {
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
pub(crate) fn meta_credit_pill(idx: usize, role: &str, name: &str, instrument: Option<&str>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
            this.invalidate_each(Dirty::modal(), cx);
        }))
        .into_any_element()
}
