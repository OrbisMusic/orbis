pub mod card;
pub mod detail;
mod profile;
pub mod state;
#[cfg(test)]
mod tests;

pub use state::ArtistsViewState;

use self::card::{ArtistCardData, render_artist_card};
use self::detail::render_artist_detail;
use self::state::{ArtistIndexGroup, ArtistSort, artist_index_groups, artist_key, filter_sorted_artists, sort_artists, visible_artist_track_ids};
use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tracks::page_rows::windowed_rows;
use crate::view_controls::{render_focus_fav_controls, render_play_shuffle_pill, render_sort_select};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::LocaleId;
use std::rc::Rc;

impl OrbisApp {
    /// Every artist in the library, grouped once per catalog edit. Resolve only the ones drawn.
    pub fn artist_groups(&self) -> Rc<Vec<ArtistIndexGroup>> {
        let fp = crate::tracks::TracksViewState::tracks_fingerprint(&self.tracks, self.tracks_rev);
        self.artist_groups_cache.get(fp, || artist_index_groups(&self.tracks))
    }

    /// Positions in `artist_groups()` the Artists grid shows, filtered and sorted once per change of its controls.
    pub fn artist_order(&self, groups: &[ArtistIndexGroup]) -> Rc<Vec<usize>> {
        let v = &self.artists_view;
        let fp = crate::tracks::TracksViewState::tracks_fingerprint(&self.tracks, self.tracks_rev);
        let liked = v.fav_only.then_some((self.liked_rev, self.session.liked.len()));
        let ratings = (v.sort == ArtistSort::ByRating).then_some(self.stats_rev);
        let sorted = v.sorted_cache.get((fp, v.sort, ratings), || sort_artists(groups, v.sort, &self.session.ratings));
        v.order_cache
            .get((fp, liked, &v.filter, v.sort, ratings), || filter_sorted_artists(groups, &sorted, &self.tracks, &self.session.liked, v.fav_only, &v.filter))
    }
}

pub fn render_artists_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let all_artists = app.artist_groups();
    let loc = app.session.locale;
    if let Some(selected_key) = app.artists_view.selected_artist.as_deref() {
        if let Some(grp) = all_artists.iter().find(|g| g.key == selected_key) {
            return render_artist_detail(app, grp, &all_artists, p, cx);
        }
        return render_missing_artist_fallback(loc, p, cx);
    }

    let total_n = all_artists.len();
    let artists = app.artist_order(&all_artists);
    let can_play = !artists.is_empty();
    let count_arg = if artists.len() == total_n { total_n.to_string() } else { format!("{} / {}", artists.len(), total_n) };
    let count_text = tf(loc, "artists.count", &[("n", &count_arg)]);

    let artist_ids = |this: &OrbisApp| {
        let groups = this.artist_groups();
        visible_artist_track_ids(&groups, &this.artist_order(&groups), &this.tracks)
    };
    let play_pill = render_play_shuffle_pill(
        "artists",
        None,
        t(loc, "hero.play"),
        t(loc, "genres.shuffle"),
        can_play,
        p,
        move |this| {
            let ids = artist_ids(this);
            if !ids.is_empty() {
                this.start_queue(ids, 0, t(this.session.locale, "artists.title"), None);
            }
        },
        move |this| {
            let ids = artist_ids(this);
            if !ids.is_empty() {
                this.start_shuffled_queue(ids, t(this.session.locale, "artists.title"), None);
            }
        },
        cx,
    );

    let fav_on = app.artists_view.fav_only;
    let header_actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(p.px(8.0))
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
        ))
        .child(render_sort_select(
            "artists-sort",
            app.artists_view.sort,
            ArtistSort::next,
            ArtistSort::label_key,
            |a, v| a.artists_view.sort = v,
            36.0,
            app,
            p,
            cx,
        ))
        .child(render_focus_fav_controls(
            "artists",
            false,
            fav_on,
            p,
            loc,
            |a| {
                a.artists_view.filter_active = false;
                a.refresh_lens();
                a.modal = Some(ModalKind::FacetLens);
            },
            |a| a.artists_view.fav_only = !a.artists_view.fav_only,
            cx,
        ))
        .child(play_pill);

    let grid_body: AnyElement = if artists.is_empty() {
        div()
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
            .into_any_element()
    } else {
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
    };

    div()
        .id("artists-page")
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(16.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "artists.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
                )
                .child(header_actions),
        )
        .child(grid_body)
        .into_any_element()
}

fn render_missing_artist_fallback(loc: LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
