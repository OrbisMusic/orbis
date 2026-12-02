//! Saved artist dossier (verified facts + AI profile) rendered under the artist hero.

mod about;
mod sections;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use about::{named_keys, render_about_card};
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};
use orbis_types::{ArtistMetadata, LocaleId};
use sections::{artist_chips, bullet_list, card, prose, section_title};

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

/// About section, Spotify / Apple Music style: one wide "About" card (story left, facts and lineup right),
/// a two-up "Sound" row, the era timeline, then a grid of compact connection cards.
pub(crate) fn render_profile(app: &OrbisApp, meta: &ArtistMetadata, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let narrow = app.layout.content_w < 900.0;
    // Which of the named artists the library has comes from the catalog, asked once per profile.
    let keys = named_keys(meta);
    after_render(cx, move |pages, cx| pages.want_artists_named(keys, cx));
    let about = render_about_card(app, meta, narrow, loc, p, cx);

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
                    .child(artist_chips(prefix, names, app, p, cx))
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
