//! Saved artist dossier (verified facts + AI profile) rendered under the artist hero.

use super::state::{artist_key, artist_monogram};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{ArtistMetadata, LocaleId};

fn section_title(text: impl Into<SharedString>, icon: &'static str, p: Palette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(icon_svg(icon, 15.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(text.into()))
        .into_any_element()
}

fn card(p: Palette) -> gpui::Div {
    div().w_full().p(p.px(18.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().flex_col().gap(p.px(12.0))
}

fn prose(text: &str, p: Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .children(
            text.split("\n\n")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|para| div().text_size(p.text(13.4)).line_height(p.px(21.0)).text_color(p.ink).child(para.to_string())),
        )
        .into_any_element()
}

fn link_btn(id: impl Into<SharedString>, label: &str, url: String, icon: &'static str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg(icon, 12.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label.to_string()))
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
        .into_any_element()
}

/// Name chips; names that are artists in the library open that artist's page.
fn artist_chips(prefix: &str, names: &[String], all: &[super::state::ArtistIndexGroup], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(p.px(8.0))
        .children(names.iter().take(12).enumerate().map(|(i, name)| {
            let key = artist_key(name);
            let in_library = all.iter().any(|g| g.key == key);
            let chip = div()
                .id(gpui::ElementId::Name(format!("{prefix}-{i}").into()))
                .px(p.px(11.0))
                .py(p.px(5.0))
                .rounded(p.r(999.0))
                .bg(if in_library { p.badge_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if in_library { p.badge_border } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .when(in_library, |el| el.child(icon_svg("play-fill", 9.0 * p.m.zoom, p.accent)))
                .child(div().text_size(p.text(12.0)).text_color(if in_library { p.accent } else { p.ink }).child(name.clone()));
            if in_library {
                chip.cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.artists_view.selected_artist = Some(key.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                chip.into_any_element()
            }
        }))
        .into_any_element()
}

fn bullet_list(items: &[String], p: Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .children(items.iter().take(10).map(|s| {
            div()
                .flex()
                .items_start()
                .gap(p.px(9.0))
                .child(div().mt(p.px(7.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).line_height(p.px(19.0)).text_color(p.ink).child(s.clone()))
        }))
        .into_any_element()
}

fn fact_row(label: String, value: String, p: Palette) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_start()
        .justify_between()
        .gap(p.px(12.0))
        .py(p.px(7.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .child(div().text_size(p.text(11.8)).text_color(p.subtle).flex_shrink_0().child(label))
        .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).text_right().child(value))
        .into_any_element()
}

/// "1985 – present", "1959 – 1991", or just the start year.
pub(crate) fn active_span(meta: &ArtistMetadata, loc: LocaleId) -> Option<String> {
    let year = |d: &str| d.get(..4).unwrap_or(d).to_string();
    let from = meta.active_from.as_deref().map(year)?;
    Some(match meta.active_until.as_deref() {
        Some(u) => format!("{from} – {}", year(u)),
        None => format!("{from} – {}", t(loc, "artists.present")),
    })
}

/// Call-to-action shown before a profile exists.
pub(crate) fn render_profile_cta(busy: bool, loc: LocaleId, p: Palette) -> AnyElement {
    div()
        .w_full()
        .p(p.px(22.0))
        .rounded(p.r(14.0))
        .border(p.bw())
        .border_color(p.badge_border)
        .bg(p.badge_bg)
        .flex()
        .items_center()
        .gap(p.px(16.0))
        .child(div().size(p.px(44.0)).rounded(p.r(999.0)).bg(p.card).flex().items_center().justify_center().flex_shrink_0().child(icon_svg(
            "sparkles",
            20.0 * p.m.zoom,
            p.accent,
        )))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "artists.profile_cta_title")))
                .child(
                    div()
                        .text_size(p.text(12.6))
                        .line_height(p.px(18.0))
                        .text_color(p.subtle)
                        .child(t(loc, if busy { "artists.profile_busy" } else { "artists.profile_cta_body" })),
                ),
        )
        .into_any_element()
}

/// One band member: monogram, name, role/instrument; opens the member's page when they are in the library.
fn member_row(i: usize, name: &str, detail: Option<String>, all: &[super::state::ArtistIndexGroup], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let key = artist_key(name);
    let in_library = all.iter().any(|g| g.key == key);
    let row = div()
        .id(gpui::ElementId::Name(format!("art-member-{i}").into()))
        .w_full()
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .p(p.px(6.0))
        .rounded(p.r(10.0))
        .child(
            div()
                .size(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .text_size(p.text(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(p.accent)
                .child(artist_monogram(name)),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(div().truncate().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(name.to_string()))
                .when_some(detail, |el, d| el.child(div().truncate().text_size(p.text(11.8)).text_color(p.subtle).child(d))),
        );
    if in_library {
        row.cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.artists_view.selected_artist = Some(key.clone());
                cx.notify();
            }))
            .into_any_element()
    } else {
        row.into_any_element()
    }
}

fn small_label(text: impl Into<SharedString>, p: Palette) -> AnyElement {
    div().text_size(p.text(10.8)).font_weight(FontWeight::BOLD).text_color(p.muted).child(text.into()).into_any_element()
}

/// About section, Spotify / Apple Music style: one wide "About" card (story left, facts and lineup right),
/// a two-up "Sound" row, the era timeline, then a grid of compact connection cards.
pub(crate) fn render_profile(
    app: &OrbisApp,
    meta: &ArtistMetadata,
    all: &[super::state::ArtistIndexGroup],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let narrow = app.layout.content_w < 900.0;

    // --- About card ---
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
    // AI lineup carries roles; verified names fill in anyone it missed.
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
                .children(lineup.into_iter().take(12).enumerate().map(|(i, (n, d))| member_row(i, &n, d, all, p, cx))),
        );
    }
    let about = div()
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
        .child(side);

    // --- Sound: signature + listening notes side by side ---
    let sound: Vec<AnyElement> = [("artists.signature", "audio-lines", &meta.musical_signature), ("artists.listening", "headphones", &meta.listening_notes)]
        .into_iter()
        .filter(|(_, _, text)| !text.trim().is_empty())
        .map(|(key, icon, text)| card(p).flex_1().min_w(p.px(300.0)).child(section_title(t(loc, key), icon, p)).child(prose(text, p)).into_any_element())
        .collect();

    // --- Era timeline ---
    let eras = (!meta.eras.is_empty()).then(|| {
        let n = meta.eras.len();
        let rows = meta.eras.iter().enumerate().map(|(i, era)| {
            div()
                .flex()
                .gap(p.px(14.0))
                .child(
                    div()
                        .w(p.px(14.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .flex_shrink_0()
                        .child(div().mt(p.px(4.0)).size(p.px(11.0)).rounded(p.r(999.0)).bg(p.accent).border(p.px(2.0)).border_color(p.badge_border))
                        .when(i + 1 < n, |el| el.child(div().flex_1().w(p.px(2.0)).min_h(p.px(24.0)).bg(p.edge))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .pb(p.px(if i + 1 < n { 14.0 } else { 0.0 }))
                        .flex()
                        .flex_col()
                        .gap(p.px(3.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(
                                    div()
                                        .px(p.px(8.0))
                                        .py(p.px(2.0))
                                        .rounded(p.r(999.0))
                                        .bg(p.badge_bg)
                                        .text_size(p.text(10.8))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.accent)
                                        .child(era.period.clone()),
                                )
                                .child(div().text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(era.title.clone())),
                        )
                        .child(div().text_size(p.text(12.6)).line_height(p.px(19.0)).text_color(p.subtle).child(era.summary.clone())),
                )
        });
        card(p).child(section_title(t(loc, "artists.eras"), "history", p)).child(div().flex().flex_col().children(rows))
    });

    // --- Connections grid ---
    let mut grid: Vec<AnyElement> = Vec::new();
    for (key, icon, names, prefix) in [
        ("artists.similar", "radio", &meta.similar_artists, "art-sim"),
        ("artists.influences", "arrow-down", &meta.key_influences, "art-inf"),
        ("artists.influenced", "arrow-up", &meta.influenced, "art-infd"),
    ] {
        if !names.is_empty() {
            grid.push(
                card(p)
                    .flex_1()
                    .min_w(p.px(280.0))
                    .child(section_title(t(loc, key), icon, p))
                    .child(artist_chips(prefix, names, all, p, cx))
                    .into_any_element(),
            );
        }
    }
    for (key, icon, items) in [
        ("artists.essential", "disc-3", &meta.essential_albums),
        ("artists.signature_tracks", "music-2", &meta.signature_tracks),
        ("artists.fun_facts", "sparkles", &meta.fun_facts),
    ] {
        if !items.is_empty() {
            grid.push(card(p).flex_1().min_w(p.px(280.0)).child(section_title(t(loc, key), icon, p)).child(bullet_list(items, p)).into_any_element());
        }
    }

    let sources: Vec<&str> = [meta.online_source.as_deref(), Some(meta.generated_by.as_str())].into_iter().flatten().filter(|s| !s.is_empty()).collect();
    let footer = (!sources.is_empty())
        .then(|| div().text_size(p.text(11.0)).text_color(p.muted).child(tf(loc, "artists.sources", &[("sources", &sources.join(" · "))])));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(16.0))
        .child(about)
        .when(!sound.is_empty(), |el| el.child(div().w_full().flex().flex_wrap().gap(p.px(16.0)).items_start().children(sound)))
        .children(eras)
        .when(!grid.is_empty(), |el| el.child(div().w_full().flex().flex_wrap().gap(p.px(16.0)).items_start().children(grid)))
        .children(footer)
        .into_any_element()
}
