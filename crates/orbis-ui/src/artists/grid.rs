use super::card::{ArtistCardData, render_artist_card};
use super::state::{artist_key, artist_monogram};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::{row_range, windowed_rows};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::LocaleId;
use orbis_types::library_query::Listing;

pub(crate) fn artist_grid_metrics(app: &OrbisApp, p: Palette) -> (usize, gpui::Pixels, f32, f32) {
    let cols = app.layout.artist_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 16.0 } else { 24.0 };
    let zoom = p.m.zoom.max(0.5);
    let max_col = ((app.layout.content_w / zoom) - gap * (cols.saturating_sub(1) as f32)) / cols as f32;
    let avatar_sz = app.layout.artist_avatar_sz(cols, gap).min(max_col.max(72.0));
    let row_h = p.px(avatar_sz + 53.0) + p.text((13.8 + 11.8) * 1.618);
    (cols, row_h, gap, avatar_sz)
}

/// The artist cards the catalog lists, a page at a time: cards not read yet leave their cell blank in a row of the same
/// height, and the lead track of each drawn card (its cover) comes from the track cache.
pub(super) fn render_artists_grid_body(app: &OrbisApp, fav_on: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let src = &app.pages.artists;
    let (cols, row_h, gap, avatar_sz) = artist_grid_metrics(app, p);
    let count = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let row_count = count.div_ceil(cols);
    let cur_artist = app.current_track().map(|t| artist_key(&t.artist)).unwrap_or_default();
    let is_live = app.is_playing();

    // Always schedule the listing query before early-returning an empty state, so navigation / filter
    // changes kick off the DB read instead of staying stuck on "empty".
    let (top, vh) = app.artists_view.grid_window.get();
    let rows = row_range(top, vh, f32::from(row_h), row_count);
    let wanted = (rows.start * cols) as u64..((rows.end * cols).min(count)) as u64;
    let leads: Vec<String> = (wanted.start..wanted.end).filter_map(|n| src.row(n)).map(|g| g.lead_id.clone()).collect();
    let listing = Listing::Artists(app.artists_view.query());
    after_render(cx, move |pages, cx| {
        pages.artists.set_listing(listing);
        pages.artists.want(wanted, cx);
        for id in &leads {
            pages.cache.get(id, cx);
        }
    });

    if src.is_empty() {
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
            .when(
                fav_on
                    || !app.artists_view.filter.is_empty()
                    || app.artists_view.focus_format.is_some()
                    || app.artists_view.focus_genre.is_some()
                    || app.artists_view.min_rating > 0,
                |el| {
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
                                this.artists_view.focus_format = None;
                                this.artists_view.focus_genre = None;
                                this.artists_view.min_rating = 0;
                                this.artists_view.clear_filter();
                                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                            })),
                    )
                },
            )
            .into_any_element();
    }

    windowed_rows(&app.artists_view.grid_window, row_count, row_h, |row_idx| {
        let start = row_idx * cols;
        let end = (start + cols).min(count);
        let mut row_cards: Vec<AnyElement> = (start..end)
            .enumerate()
            .map(|(col_idx, i)| {
                let Some(g) = src.row(i as u64) else { return div().flex_1().min_w(p.px(0.0)).into_any_element() };
                let card = ArtistCardData {
                    rating: app.rating(&crate::rating::artist_key(&g.key)),
                    key: g.key.clone(),
                    name: g.name.clone(),
                    monogram: artist_monogram(&g.name),
                    album_count: usize::try_from(g.album_count).unwrap_or(usize::MAX),
                    track_count: usize::try_from(g.track_count).unwrap_or(usize::MAX),
                    lead_id: g.lead_id.clone(),
                    cover_path: app.pages.cache.cached(&g.lead_id).and_then(|t| t.cover_path.clone()),
                };
                render_artist_card((row_idx, col_idx), avatar_sz, &card, &cur_artist, is_live, app.alpha_flash_for_artist(i), loc, p, cx)
            })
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
                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                })),
        )
        .into_any_element()
}
