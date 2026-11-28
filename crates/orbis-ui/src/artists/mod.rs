pub mod card;
pub mod detail;
mod profile;
pub mod state;
#[cfg(test)]
mod tests;

pub use state::ArtistsViewState;

use self::card::{ArtistCardData, render_artist_card};
use self::detail::render_artist_detail;
use self::state::{artist_key, filter_and_sort_artists, group_artists, visible_artist_track_ids};
use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba, uniform_list,
};
use orbis_types::LocaleId;
use std::sync::Arc;

pub fn render_artists_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let all_artists = group_artists(&app.tracks);
    let loc = app.session.locale;
    if let Some(selected_key) = app.artists_view.selected_artist.as_deref() {
        if let Some(grp) = all_artists.iter().find(|g| g.key == selected_key) {
            return render_artist_detail(app, grp, &all_artists, p, cx);
        }
        return render_missing_artist_fallback(loc, p, cx);
    }

    let total_n = all_artists.len();
    let artists = filter_and_sort_artists(
        all_artists,
        &app.session.liked,
        app.artists_view.fav_only,
        &app.artists_view.filter,
        app.artists_view.sort,
        &app.session.ratings,
    );
    let can_play = !artists.is_empty();
    let count_arg = if artists.len() == total_n { total_n.to_string() } else { format!("{} / {}", artists.len(), total_n) };
    let count_text = tf(loc, "artists.count", &[("n", &count_arg)]);

    let play_pill = div()
        .h(p.px(38.0)).rounded(p.r(999.0)).bg(p.primary_btn).overflow_hidden()
        .flex().items_center().opacity(if can_play { 1.0 } else { 0.45 })
        .child(
            div()
                .id("artists-play-all")
                .h_full().pl(p.px(18.0)).pr(p.px(14.0)).flex().items_center().gap(p.px(8.0)).cursor_pointer().hover(|s| s.opacity(0.88))
                .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(t(loc, "hero.play")))
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids = visible_artist_track_ids(&this.tracks, &this.session.liked, &this.session.ratings, &this.artists_view);
                    if !ids.is_empty() {
                        this.start_queue(ids, 0, t(this.session.locale, "artists.title"), None);
                        cx.notify();
                    }
                })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id("artists-shuffle-all")
                .h_full().pl(p.px(11.0)).pr(p.px(14.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.opacity(0.85))
                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.primary_ink))
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids = visible_artist_track_ids(&this.tracks, &this.session.liked, &this.session.ratings, &this.artists_view);
                    if !ids.is_empty() {
                        this.start_shuffled_queue(ids, t(this.session.locale, "artists.title"), None);
                        cx.notify();
                    }
                })),
        );

    let fav_on = app.artists_view.fav_only;
    let header_actions = div().flex().items_center().gap(p.px(10.0))
                .child(
                    div()
                        .id("artists-focus-btn")
                        .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                        .cursor_pointer().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(icon_svg("chevron-right", 13.5 * p.m.zoom, p.muted))
                        .child(t(loc, "albums.focus"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.artists_view.filter_active = false;
                            this.refresh_lens();
                            this.modal = Some(ModalKind::FacetLens);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("artists-fav-toggle")
                        .size(p.px(30.0)).rounded(p.r(999.0)).border(p.bw())
                        .bg(if fav_on { p.active_glass } else { rgba(0x00000000) })
                        .border_color(if fav_on { p.accent } else { p.edge })
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg(if fav_on { "heart-fill" } else { "heart" }, 13.5 * p.m.zoom, if fav_on { p.accent } else { p.subtle }))
                        .on_click(cx.listener(|this, _, _, cx| { this.artists_view.fav_only = !this.artists_view.fav_only; cx.notify(); })),
                )
        .child(play_pill);
    let toolbar = div()
        .w_full().mb(p.px(20.0)).pb(p.px(12.0)).border_b(p.bw()).border_color(p.row_border)
        .flex().flex_wrap().items_center().justify_end().gap(p.px(10.0))
        .child(
            div().flex().items_center().gap(p.px(8.0))
                .child(
                    div()
                        .id("artists-sort-btn")
                        .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0)).flex().items_center().gap(p.px(5.0))
                        .cursor_pointer().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(t(loc, app.artists_view.sort.label_key()))
                        .child(icon_svg("chevron-down", 13.5 * p.m.zoom, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| { this.artists_view.sort = this.artists_view.sort.next(); cx.notify(); })),
                )
                .child(render_filter_control(
                    app,
                    FilterControlSpec {
                        id_prefix: "artists",
                        placeholder_key: "artists.filter_placeholder",
                        active: app.artists_view.filter_active,
                        query: &app.artists_view.filter,
                        on_activate: |this| this.artists_view.filter_active = true,
                        on_clear: |this| this.artists_view.clear_filter(),
                    },
                    p,
                    cx,
                )),
        );

    let grid_body: AnyElement = if artists.is_empty() {
        div()
            .w_full().py(p.px(54.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
            .flex().flex_col().items_center().gap(p.px(10.0))
            .child(icon_svg("users", 30.0 * p.m.zoom, p.muted))
            .child(div().text_size(p.text(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "artists.empty")))
            .when(fav_on || !app.artists_view.filter.is_empty(), |el| {
                el.child(
                    div()
                        .id("artists-reset-filters")
                        .mt(p.px(4.0)).h(p.px(32.0)).px(p.px(14.0)).rounded(p.r(999.0))
                        .bg(p.active_glass).border(p.bw()).border_color(p.badge_border)
                        .flex().items_center().cursor_pointer().hover(|s| s.border_color(p.accent))
                        .text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                        .child(t(loc, "albums.clear_filters"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.artists_view.fav_only = false;
                            this.artists_view.clear_filter();
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    } else {
        let cols = app.layout.artist_cols().max(1);
        let gap = if app.layout.content_w < 640.0 { 16.0 } else { 24.0 };
        let avatar_sz = app.layout.artist_avatar_sz(cols, gap);
        let cards: Arc<Vec<ArtistCardData>> = Arc::new(
            artists
                .into_iter()
                .map(|g| ArtistCardData {
                    rating: app.rating(&crate::rating::artist_key(&g.key)),
                    key: g.key,
                    name: g.name,
                    monogram: g.monogram,
                    album_count: g.album_count,
                    track_count: g.tracks.len(),
                    lead_id: g.lead.id.clone(),
                    cover_path: g.lead.cover_path.clone(),
                })
                .collect(),
        );
        let row_count = cards.len().div_ceil(cols);
        uniform_list(
            "artists-grid-scroll",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let cur_artist = this.current_track().map(|t| artist_key(&t.artist)).unwrap_or_default();
                let is_live = this.is_playing();
                let loc = this.session.locale;
                let mut rows = Vec::with_capacity(range.len());
                for row_idx in range {
                    let start = row_idx * cols;
                    let end = (start + cols).min(cards.len());
                    let mut row_cards: Vec<AnyElement> = (start..end)
                        .enumerate()
                        .map(|(col_idx, i)| render_artist_card((row_idx, col_idx), avatar_sz, &cards[i], &cur_artist, is_live, loc, p, cx))
                        .collect();
                    row_cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
                    rows.push(div().w_full().pb(p.px(26.0)).flex().gap(p.px(gap)).children(row_cards).into_any_element());
                }
                rows
            }),
        )
        .flex_1().min_h(p.px(0.0)).w_full().pb(p.px(36.0))
        .into_any_element()
    };

    div()
        .id("artists-page")
        .flex_1().min_h(p.px(0.0)).w_full().overflow_hidden().flex().flex_col()
        .child(
            div().flex_shrink_0().mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(16.0))
                .flex().flex_wrap().items_center().justify_between().gap(p.px(12.0))
                .child(
                    div().flex().items_end()
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "artists.title")))
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
                )
                .child(header_actions),
        )
        .child(div().flex_shrink_0().child(toolbar))
        .child(grid_body)
        .into_any_element()
}

fn render_missing_artist_fallback(loc: LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .w_full().mt(p.px(54.0)).py(p.px(54.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex().flex_col().items_center().gap(p.px(12.0))
        .child(icon_svg("users", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "artists.empty")))
        .child(
            div()
                .id("art-missing-back")
                .h(p.px(32.0)).pl(p.px(10.0)).pr(p.px(14.0)).rounded(p.r(999.0))
                .bg(p.active_glass).border(p.bw()).border_color(p.badge_border)
                .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "artists.title")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.artists_view.selected_artist = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}
