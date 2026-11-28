//! Saved artist dossier (verified facts + AI profile) rendered under the artist hero.

use super::state::{ArtistGroup, artist_key};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{ArtistMetadata, LocaleId};

fn section_title(text: impl Into<SharedString>, icon: &'static str, p: Palette) -> AnyElement {
    div()
        .flex().items_center().gap(p.px(8.0))
        .child(icon_svg(icon, 15.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(text.into()))
        .into_any_element()
}

fn card(p: Palette) -> gpui::Div {
    div().w_full().p(p.px(18.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().flex_col().gap(p.px(12.0))
}

fn prose(text: &str, p: Palette) -> AnyElement {
    div()
        .flex().flex_col().gap(p.px(10.0))
        .children(text.split("\n\n").map(str::trim).filter(|s| !s.is_empty()).map(|para| {
            div().text_size(p.text(13.4)).line_height(p.px(21.0)).text_color(p.ink).child(para.to_string())
        }))
        .into_any_element()
}

fn link_btn(id: impl Into<SharedString>, label: &str, url: String, icon: &'static str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(p.px(28.0)).px(p.px(11.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
        .child(icon_svg(icon, 12.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label.to_string()))
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
        .into_any_element()
}

/// Name chips; names that are artists in the library open that artist's page.
fn artist_chips(prefix: &str, names: &[String], all: &[ArtistGroup<'_>], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .flex().flex_wrap().gap(p.px(8.0))
        .children(names.iter().take(12).enumerate().map(|(i, name)| {
            let key = artist_key(name);
            let in_library = all.iter().any(|g| g.key == key);
            let chip = div()
                .id(gpui::ElementId::Name(format!("{prefix}-{i}").into()))
                .px(p.px(11.0)).py(p.px(5.0)).rounded(p.r(999.0))
                .bg(if in_library { p.badge_bg } else { p.canvas }).border(p.bw())
                .border_color(if in_library { p.badge_border } else { p.edge })
                .flex().items_center().gap(p.px(5.0))
                .when(in_library, |el| el.child(icon_svg("play-fill", 9.0 * p.m.zoom, p.accent)))
                .child(div().text_size(p.text(12.0)).text_color(if in_library { p.accent } else { p.ink }).child(name.clone()));
            if in_library {
                chip.cursor_pointer().hover(|s| s.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| { this.artists_view.selected_artist = Some(key.clone()); cx.notify(); }))
                    .into_any_element()
            } else {
                chip.into_any_element()
            }
        }))
        .into_any_element()
}

fn bullet_list(items: &[String], p: Palette) -> AnyElement {
    div()
        .flex().flex_col().gap(p.px(8.0))
        .children(items.iter().take(10).map(|s| {
            div().flex().items_start().gap(p.px(9.0))
                .child(div().mt(p.px(7.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).line_height(p.px(19.0)).text_color(p.ink).child(s.clone()))
        }))
        .into_any_element()
}

fn fact_row(label: String, value: String, p: Palette) -> AnyElement {
    div()
        .w_full().flex().items_start().justify_between().gap(p.px(12.0)).py(p.px(7.0)).border_b(p.bw()).border_color(p.edge)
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
        .w_full().p(p.px(22.0)).rounded(p.r(14.0)).border(p.bw()).border_color(p.badge_border).bg(p.badge_bg)
        .flex().items_center().gap(p.px(16.0))
        .child(div().size(p.px(44.0)).rounded(p.r(999.0)).bg(p.card).flex().items_center().justify_center().flex_shrink_0()
            .child(icon_svg("sparkles", 20.0 * p.m.zoom, p.accent)))
        .child(div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(4.0))
            .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "artists.profile_cta_title")))
            .child(div().text_size(p.text(12.6)).line_height(p.px(18.0)).text_color(p.subtle).child(t(loc, if busy { "artists.profile_busy" } else { "artists.profile_cta_body" }))))
        .into_any_element()
}

/// Two-column dossier: story on the left (bio, signature, timeline, listening notes), facts and
/// connections on the right. Collapses to one column on narrow windows.
pub(crate) fn render_profile(app: &OrbisApp, meta: &ArtistMetadata, all: &[ArtistGroup<'_>], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let narrow = app.layout.content_w < 900.0;

    let mut story: Vec<AnyElement> = Vec::new();
    let bio = if meta.biography.trim().is_empty() { meta.wiki_extract.clone().unwrap_or_default() } else { meta.biography.clone() };
    if !bio.trim().is_empty() || meta.wiki_extract.is_some() {
        let mut c = card(p).child(section_title(t(loc, "artists.bio"), "mic-vocal", p));
        if !bio.trim().is_empty() {
            c = c.child(prose(&bio, p));
        }
        // Wikipedia's own words, quoted, when the AI bio is the main text.
        if let Some(extract) = meta.wiki_extract.as_deref().filter(|e| *e != bio) {
            c = c.child(
                div().pl(p.px(14.0)).border_l(p.px(3.0)).border_color(p.accent)
                    .text_size(p.text(12.6)).line_height(p.px(19.0)).italic().text_color(p.subtle).child(extract.to_string()),
            );
        }
        if let Some(url) = meta.wiki_url.clone() {
            c = c.child(div().flex().child(link_btn("art-wiki", t(loc, "artists.wikipedia"), url, "globe", p, cx)));
        }
        story.push(c.into_any_element());
    }
    if !meta.musical_signature.trim().is_empty() {
        story.push(card(p).child(section_title(t(loc, "artists.signature"), "audio-lines", p)).child(prose(&meta.musical_signature, p)).into_any_element());
    }
    if !meta.eras.is_empty() {
        let n = meta.eras.len();
        let rows = meta.eras.iter().enumerate().map(|(i, era)| {
            div().flex().gap(p.px(14.0))
                .child(div().w(p.px(14.0)).flex().flex_col().items_center().flex_shrink_0()
                    .child(div().mt(p.px(4.0)).size(p.px(11.0)).rounded(p.r(999.0)).bg(p.accent).border(p.px(2.0)).border_color(p.badge_border))
                    .when(i + 1 < n, |el| el.child(div().flex_1().w(p.px(2.0)).min_h(p.px(24.0)).bg(p.edge))))
                .child(div().flex_1().min_w(p.px(0.0)).pb(p.px(if i + 1 < n { 14.0 } else { 0.0 })).flex().flex_col().gap(p.px(3.0))
                    .child(div().flex().flex_wrap().items_center().gap(p.px(8.0))
                        .child(div().px(p.px(8.0)).py(p.px(2.0)).rounded(p.r(999.0)).bg(p.badge_bg).text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(era.period.clone()))
                        .child(div().text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(era.title.clone())))
                    .child(div().text_size(p.text(12.6)).line_height(p.px(19.0)).text_color(p.subtle).child(era.summary.clone())))
        });
        story.push(card(p).child(section_title(t(loc, "artists.eras"), "history", p)).child(div().flex().flex_col().children(rows)).into_any_element());
    }
    if !meta.listening_notes.trim().is_empty() {
        story.push(card(p).child(section_title(t(loc, "artists.listening"), "headphones", p)).child(prose(&meta.listening_notes, p)).into_any_element());
    }

    let mut side: Vec<AnyElement> = Vec::new();
    let mut facts: Vec<AnyElement> = Vec::new();
    let mut fact = |key: &'static str, v: Option<String>| if let Some(v) = v.filter(|v| !v.trim().is_empty()) { facts.push(fact_row(t(loc, key).to_string(), v, p)); };
    fact("artists.fact_type", meta.artist_type.clone());
    fact("artists.fact_origin", meta.origin.clone());
    fact("artists.fact_country", meta.country.clone());
    fact("artists.fact_active", active_span(meta, loc));
    let has_facts = !facts.is_empty() || !meta.members.is_empty() || meta.official_url.is_some();
    if has_facts {
        let mut c = card(p).child(section_title(t(loc, "artists.facts"), "info", p)).child(div().flex().flex_col().children(facts));
        if !meta.members.is_empty() {
            c = c.child(div().flex().flex_col().gap(p.px(8.0))
                .child(div().text_size(p.text(11.8)).text_color(p.subtle).child(t(loc, "artists.fact_members")))
                .child(artist_chips("art-mem", &meta.members, all, p, cx)));
        }
        if let Some(url) = meta.official_url.clone() {
            c = c.child(div().flex().child(link_btn("art-site", t(loc, "artists.official_site"), url, "globe", p, cx)));
        }
        side.push(c.into_any_element());
    }
    for (key, icon, names, prefix) in [
        ("artists.similar", "radio", &meta.similar_artists, "art-sim"),
        ("artists.influences", "arrow-down", &meta.key_influences, "art-inf"),
        ("artists.influenced", "arrow-up", &meta.influenced, "art-infd"),
    ] {
        if !names.is_empty() {
            side.push(card(p).child(section_title(t(loc, key), icon, p)).child(artist_chips(prefix, names, all, p, cx)).into_any_element());
        }
    }
    for (key, icon, items) in [
        ("artists.essential", "disc-3", &meta.essential_albums),
        ("artists.signature_tracks", "music-2", &meta.signature_tracks),
        ("artists.fun_facts", "sparkles", &meta.fun_facts),
    ] {
        if !items.is_empty() {
            side.push(card(p).child(section_title(t(loc, key), icon, p)).child(bullet_list(items, p)).into_any_element());
        }
    }

    let sources: Vec<&str> = [meta.online_source.as_deref(), Some(meta.generated_by.as_str())].into_iter().flatten().filter(|s| !s.is_empty()).collect();
    let footer = (!sources.is_empty()).then(|| {
        div().text_size(p.text(11.0)).text_color(p.muted).child(tf(loc, "artists.sources", &[("sources", &sources.join(" · "))]))
    });

    let story_col = div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(16.0)).children(story);
    let side_col = div().when(!narrow, |el| el.w(p.px(320.0)).flex_shrink_0()).when(narrow, |el| el.w_full())
        .flex().flex_col().gap(p.px(16.0)).children(side);
    div()
        .w_full().flex().flex_col().gap(p.px(10.0))
        .child(div().w_full().flex().gap(p.px(16.0)).when(narrow, |el| el.flex_col()).items_start().child(story_col).child(side_col))
        .children(footer)
        .into_any_element()
}
