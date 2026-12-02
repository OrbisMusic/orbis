use super::card::{ArtistCardData, render_artist_card};
use super::state::{ArtistIndexGroup, artist_key};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::windowed_rows;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::LocaleId;

pub(super) fn render_artists_grid_body(
    app: &OrbisApp,
    all_artists: &[ArtistIndexGroup],
    artists: &[usize],
    fav_on: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    if artists.is_empty() {
        return div()
            .w_full()
            .py(p.px(54.0))
            .rounded(p.r(14.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(10.0))
            .child(icon_svg("users", 30.0 * p.m.zoom, p.muted))
            .child(div().text_size(p.text(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "artists.empty")))
            .when(fav_on || !app.artists_view.filter.is_empty(), |el| {
                el.child(
                    div()
                        .id("artists-reset-filters")
                        .mt(p.px(4.0))
                        .h(p.px(32.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child(t(loc, "albums.clear_filters"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.artists_view.fav_only = false;
                            this.artists_view.clear_filter();
                            cx.notify();
                        })),
                )
            })
            .into_any_element();
    }

    let cols = app.layout.artist_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 16.0 } else { 24.0 };
    let avatar_sz = app.layout.artist_avatar_sz(cols, gap);
    // Card data for the drawn rows only: a million-track library has ~100k artists.
    let card = |i: usize| {
        let g = &all_artists[artists[i]];
        let lead = &app.tracks[g.lead];
        ArtistCardData {
            rating: app.rating(&crate::rating::artist_key(&g.key)),
            key: g.key.clone(),
            name: g.name.clone(),
            monogram: g.monogram.clone(),
            album_count: g.album_count,
            track_count: g.tracks.len(),
            lead_id: lead.id.clone(),
            cover_path: lead.cover_path.clone(),
        }
    };
    let row_count = artists.len().div_ceil(cols);
    let cur_artist = app.current_track().map(|t| artist_key(&t.artist)).unwrap_or_default();
    let is_live = app.is_playing();
    // Avatar + margins + stars + 26px gap (px), plus name and meta lines (font-scaled, line-height 1.618);
    // fixed so the windowed spacers stay exact.
    let row_h = p.px(avatar_sz + 53.0) + p.text((13.8 + 11.8) * 1.618);
    windowed_rows(&app.artists_view.grid_window, row_count, row_h, |row_idx| {
        let start = row_idx * cols;
        let end = (start + cols).min(artists.len());
        let mut row_cards: Vec<AnyElement> = (start..end)
            .enumerate()
            .map(|(col_idx, i)| render_artist_card((row_idx, col_idx), avatar_sz, &card(i), &cur_artist, is_live, loc, p, cx))
            .collect();
        row_cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(row_cards).into_any_element()
    })
    .pb(p.px(36.0))
    .into_any_element()
}

pub(super) fn render_missing_artist_fallback(loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .w_full()
        .mt(p.px(54.0))
        .py(p.px(54.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(icon_svg("users", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "artists.empty")))
        .child(
            div()
                .id("art-missing-back")
                .h(p.px(32.0))
                .pl(p.px(10.0))
                .pr(p.px(14.0))
                .rounded(p.r(999.0))
                .bg(p.active_glass)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "artists.title")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.artists_view.selected_artist = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}
