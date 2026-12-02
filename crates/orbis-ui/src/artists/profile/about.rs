use super::active_span;
use super::sections::{fact_row, link_btn, member_row, prose, small_label};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, ParentElement, Styled, div, prelude::*};
use orbis_types::{ArtistMetadata, LocaleId};

pub(super) fn render_about_card(app: &OrbisApp, meta: &ArtistMetadata, narrow: bool, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Div {
    let bio = if meta.biography.trim().is_empty() { meta.wiki_extract.clone().unwrap_or_default() } else { meta.biography.clone() };
    let mut story = div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(14.0));
    if !meta.tagline.trim().is_empty() {
        story = story.child(
            div().text_size(p.text(19.0)).line_height(p.px(27.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(meta.tagline.trim().to_string()),
        );
    }
    if !bio.trim().is_empty() {
        story = story.child(prose(&bio, p));
    }
    // Wikipedia's own words, quoted, when the AI bio is the main text.
    if let Some(extract) = meta.wiki_extract.as_deref().filter(|e| *e != bio) {
        story = story.child(
            div()
                .pl(p.px(14.0))
                .border_l(p.px(3.0))
                .border_color(p.accent)
                .text_size(p.text(12.6))
                .line_height(p.px(19.0))
                .italic()
                .text_color(p.subtle)
                .child(extract.to_string()),
        );
    }
    let links: Vec<AnyElement> = [
        // Only web links: a stored URL must never open a local file or app scheme.
        meta.wiki_url.clone().filter(|u| u.starts_with("https://")).map(|u| link_btn("art-wiki", t(loc, "artists.wikipedia"), u, "globe", p, cx)),
        meta.official_url.clone().filter(|u| u.starts_with("https://")).map(|u| link_btn("art-site", t(loc, "artists.official_site"), u, "globe", p, cx)),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !links.is_empty() {
        story = story.child(div().flex().flex_wrap().gap(p.px(8.0)).children(links));
    }

    let mut facts: Vec<AnyElement> = Vec::new();
    let mut fact = |key: &'static str, v: Option<String>| {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            facts.push(fact_row(t(loc, key).to_string(), v, p));
        }
    };
    fact("artists.fact_type", meta.artist_type.clone());
    fact("artists.fact_origin", meta.origin.clone());
    fact("artists.fact_country", meta.country.clone());
    fact("artists.fact_active", active_span(meta, loc));
    let lineup = lineup(meta);
    let mut side = div().when(!narrow, |el| el.w(p.px(300.0)).flex_shrink_0()).when(narrow, |el| el.w_full()).flex().flex_col().gap(p.px(18.0));
    if !facts.is_empty() {
        side = side.child(div().flex().flex_col().child(small_label(t(loc, "artists.facts").to_uppercase(), p)).children(facts));
    }
    if !lineup.is_empty() {
        side = side.child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(small_label(t(loc, "artists.lineup").to_uppercase(), p))
                .children(lineup.into_iter().take(LINEUP_ROWS).enumerate().map(|(i, (n, d))| member_row(i, &n, d, app, p, cx))),
        );
    }
    div()
        .w_full()
        .p(p.px(if narrow { 18.0 } else { 26.0 }))
        .rounded(p.r(18.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .gap(p.px(32.0))
        .when(narrow, |el| el.flex_col().gap(p.px(20.0)))
        .items_start()
        .child(story)
        .child(side)
}

/// How many lineup rows the card shows.
const LINEUP_ROWS: usize = 12;

/// AI lineup carries roles; verified names fill in anyone it missed.
fn lineup(meta: &ArtistMetadata) -> Vec<(String, Option<String>)> {
    let mut lineup: Vec<(String, Option<String>)> = meta
        .lineup
        .iter()
        .map(|c| {
            let detail = [Some(c.role.trim()).filter(|r| !r.is_empty()), c.instrument.as_deref().map(str::trim).filter(|i| !i.is_empty())]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            (c.name.trim().to_string(), Some(detail).filter(|d| !d.is_empty()))
        })
        .collect();
    for m in &meta.members {
        if !lineup.iter().any(|(n, _)| n.eq_ignore_ascii_case(m)) {
            lineup.push((m.clone(), None));
        }
    }
    lineup
}

/// The artist keys the profile may link to: its similar / influence chips and its shown lineup.
pub(super) fn named_keys(meta: &ArtistMetadata) -> Vec<String> {
    let chips = [&meta.similar_artists, &meta.key_influences, &meta.influenced].into_iter().flat_map(|names| names.iter().take(12).cloned());
    let members = lineup(meta).into_iter().take(LINEUP_ROWS).map(|(name, _)| name);
    let mut keys: Vec<String> = chips.chain(members).map(|name| super::super::state::artist_key(&name)).collect();
    keys.sort();
    keys.dedup();
    keys
}
