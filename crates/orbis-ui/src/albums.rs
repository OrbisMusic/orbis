use crate::album_card::{FilterControlSpec, render_album_card, render_filter_control};
use crate::album_detail::render_album_detail;
use crate::album_logic::AlbumSort;
use crate::album_logic::AlbumViewQuery;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::rating::album_key;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tracks::page_rows::windowed_rows;
use crate::view_controls::{render_focus_fav_controls, render_play_shuffle_pill, render_sort_select};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use std::sync::Arc;

pub fn render_albums_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(selected_key) = app.selected_album.as_deref()
        && let Some(grp) = app.album_cache.find(&app.tracks, app.tracks_rev, selected_key)
    {
        return render_album_detail(app, &grp, p, cx);
    }

    let loc = app.session.locale;
    let total_n = app.album_cache.groups(&app.tracks, app.tracks_rev).len();
    let q = AlbumViewQuery {
        liked: &app.session.liked,
        liked_rev: app.liked_rev,
        fav_only: app.album_fav_only,
        query: &app.album_filter,
        sort: app.album_sort,
        stats_rev: app.stats_rev,
    };
    let view = app.album_cache.view("albums", &app.tracks, app.tracks_rev, &q, &app.session.ratings, &app.album_dates);
    let (cards, visible_ids) = (Arc::clone(&view.cards), Arc::clone(&view.track_ids));
    let visible_ids_shuf = Arc::clone(&visible_ids);
    let count_arg = if cards.len() == total_n { total_n.to_string() } else { format!("{} / {}", cards.len(), total_n) };
    let count_text = tf(loc, "shelf.albums_count", &[("n", &count_arg)]);

    let has_items = !visible_ids.is_empty();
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
            move |this| this.start_queue(visible_ids.to_vec(), 0, t(this.session.locale, "albums.title"), None),
            move |this| this.start_shuffled_queue(visible_ids_shuf.to_vec(), t(this.session.locale, "albums.title"), None),
            cx,
        ));

    let grid_body: AnyElement = if cards.is_empty() {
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
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    } else {
        let cols = app.layout.album_cols().max(1);
        let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
        let card_h = app.layout.album_card_h(cols, gap);
        let row_count = cards.len().div_ceil(cols);
        let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
        let is_live = app.is_playing();
        // Cover + margins + stars + 20px gap (px), plus title and artist lines (font-scaled, line-height 1.618);
        // fixed so the windowed spacers stay exact.
        let row_h = p.px(card_h + 44.0) + p.text((13.8 + 12.2) * 1.618);
        windowed_rows(&app.album_grid_window, row_count, row_h, |row_idx| {
            let start = row_idx * cols;
            let end = (start + cols).min(cards.len());
            let mut row_cards: Vec<AnyElement> = (start..end)
                .enumerate()
                .map(|(col_idx, i)| render_album_card((row_idx, col_idx), card_h, &cards[i], (cur_id, is_live), app.rating(&album_key(&cards[i].key)), p, cx))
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
