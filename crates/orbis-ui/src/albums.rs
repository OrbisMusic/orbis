use crate::album_card::{AlbumCardData, FilterControlSpec, album_card, render_filter_control};
use crate::album_detail::render_album_detail;
use crate::album_logic::AlbumSort;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_view::{after_render, album_tracks_query};
use crate::rating::album_key;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tracks::page_rows::{row_range, windowed_rows};
use crate::view_controls::{render_focus_fav_controls, render_play_shuffle_pill, render_sort_select};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::library_query::{AlbumQuery, Listing};
use orbis_types::{QueueFill, Track};

#[cfg(test)]
mod oracle_tests;

impl OrbisApp {
    /// The grid's query: its favourites switch, text filter and sort.
    fn album_query(&self) -> AlbumQuery {
        AlbumQuery { fav_only: self.album_fav_only, query: self.album_filter.clone(), sort: self.album_sort }
    }

    /// Plays every album the grid lists, album by album (Play keeps the first track first, Shuffle all does not).
    fn play_album_grid(&mut self, shuffle_all: bool) {
        let (query, source) = (self.album_query(), t(self.session.locale, "albums.title"));
        self.start_fill_queue(shuffle_all, source, move |shuffle_seed| QueueFill::Albums { query, from_start: !shuffle_all, shuffle_seed });
    }
}

pub fn render_albums_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(key) = app.selected_album.as_deref()
        && let Some(detail) = render_album_detail(app, key, p, cx)
    {
        return detail;
    }

    let loc = app.session.locale;
    let src = &app.pages.albums;
    let count = src.total().unwrap_or(0);
    // The whole library's albums: this listing when nothing filters it, else the facets' count (until they land, this one's).
    let filtered = app.album_fav_only || !app.album_filter.trim().is_empty();
    let library = if filtered { app.pages.facets().map_or(count, |f| f.albums) } else { count };
    let count_arg = if count == library { library.to_string() } else { format!("{count} / {library}") };
    let count_text = tf(loc, "shelf.albums_count", &[("n", &count_arg)]);

    let has_items = count > 0;
    let fav = app.album_fav_only;
    let play_actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(p.px(8.0))
        .child(render_filter_control(
            app,
            FilterControlSpec {
                id_prefix: "albums",
                placeholder_key: "albums.filter_placeholder",
                active: app.album_filter_active,
                query: &app.album_filter,
                on_activate: |this| this.album_filter_active = true,
                on_clear: |this| {
                    this.album_filter.clear();
                    this.album_filter_active = false;
                },
            },
            p,
            cx,
        ))
        .child(render_sort_select("albums-sort", app.album_sort, AlbumSort::next, AlbumSort::label_key, |a, v| a.album_sort = v, 36.0, app, p, cx))
        .child(render_focus_fav_controls(
            "albums",
            false,
            fav,
            p,
            loc,
            |a| {
                a.album_filter_active = false;
                a.refresh_lens();
                a.modal = Some(ModalKind::FacetLens);
            },
            |a| a.album_fav_only = !a.album_fav_only,
            cx,
        ))
        .child(render_play_shuffle_pill(
            "albums",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            has_items,
            p,
            |this| this.play_album_grid(false),
            |this| this.play_album_grid(true),
            cx,
        ));

    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);
    let card_count = usize::try_from(count).unwrap_or(usize::MAX);
    let row_count = card_count.div_ceil(cols);
    // Cover + margins + stars + 20px gap (px), plus title and artist lines (font-scaled, line-height 1.618);
    // fixed so the windowed spacers stay exact.
    let row_h = p.px(card_h + 44.0) + p.text((13.8 + 12.2) * 1.618);
    let (top, vh) = app.album_grid_window.get();
    let shown = row_range(top, vh, f32::from(row_h), row_count);
    let cards = (shown.start * cols).min(card_count) as u64..(shown.end * cols).min(card_count) as u64;
    let listing = Listing::Albums(app.album_query());
    after_render(cx, move |pages, cx| {
        pages.albums.set_listing(listing);
        pages.albums.want(cards, cx);
        if filtered {
            pages.want_facets(cx);
        }
    });

    let grid_body: AnyElement = if src.is_empty() {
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
            .child(icon_svg("disc-3", 30.0 * p.m.zoom, p.muted))
            .child(div().text_size(p.text(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "albums.empty")))
            .when(app.album_fav_only || !app.album_filter.is_empty(), |el| {
                el.child(
                    div()
                        .id("albums-reset-filters")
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
                            this.album_fav_only = false;
                            this.album_filter.clear();
                            this.album_filter_active = false;
                            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Albums)), cx);
                        })),
                )
            })
            .into_any_element()
    } else {
        // A card plays when the track playing is of its edition.
        let live_key = app.current_track().filter(|_| app.is_playing()).map(|t| t.cluster_key());
        windowed_rows(&app.album_grid_window, row_count, row_h, |row_idx| {
            let start = row_idx * cols;
            let end = (start + cols).min(card_count);
            let mut row_cards: Vec<AnyElement> = (start..end)
                .enumerate()
                .map(|(col_idx, i)| match src.row(i as u64) {
                    Some(lead) => render_grid_card((row_idx, col_idx), card_h, lead, live_key.as_deref(), app, p, cx),
                    None => div().flex_1().min_w(p.px(0.0)).into_any_element(), // not read yet: an empty slot
                })
                .collect();
            row_cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
            div().w_full().h(row_h).flex().gap(p.px(gap)).children(row_cards).into_any_element()
        })
        .pb(p.px(36.0))
        .into_any_element()
    };

    div()
        .id("albums-page")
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
                // Same header recipe as My Tracks (tracks/header.rs) so the two pages line up.
                .child(
                    div()
                        .flex()
                        .items_end()
                        .min_w(p.px(0.0))
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "albums.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
                )
                .child(play_actions),
        )
        .child(grid_body)
        .into_any_element()
}

/// One grid card from its album's lead track; Play plays the album from its first track.
fn render_grid_card(
    pos: (usize, usize),
    card_h: f32,
    lead: &Track,
    live_key: Option<&str>,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let key = lead.cluster_key();
    let card = AlbumCardData {
        key: key.clone(),
        lead_id: lead.id.clone(),
        album: lead.album.clone(),
        artist: lead.artist.clone(),
        cover_path: lead.cover_path.clone(),
        track_ids: Vec::new().into(),
    };
    let (playing, rating) = (live_key == Some(key.as_str()), app.rating(&album_key(&key)));
    let (lead_id, name) = (lead.id.clone(), lead.album.clone());
    let on_play = move |this: &mut OrbisApp| {
        if this.current_track().is_some_and(|c| c.cluster_key() == key) {
            this.toggle_play();
        } else {
            // shortcut: with shuffle on the lead anchors it (the old first track, the lead unless it lacks a cover).
            let start = this.session.shuffle.then(|| lead_id.clone());
            this.start_query_queue(album_tracks_query(&key), start, false, name.clone());
        }
    };
    album_card(pos, card_h, &card, (playing, rating), on_play, p, cx)
}
