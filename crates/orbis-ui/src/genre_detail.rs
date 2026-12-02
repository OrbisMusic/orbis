mod bio;
mod hero;
mod play;

use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::cover::render_genre_cover;
use crate::genre_catalog::lookup_genre_meta;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::TableScope;
use crate::tracks::page_rows::{TABLE_ROW_H, render_page_table_rows, row_range};
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use bio::genre_bio_block;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use hero::genre_hero;
use orbis_types::GenreFacts;
use orbis_types::library_query::Listing;

pub fn render_genre_detail(app: &OrbisApp, name: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cols = app.layout.album_cols().max(1);
    let facts = app.pages.genre_facts(name);
    // Until the facts are read the page shows its tracks section, not the "no tracks yet" hint.
    let has_tracks = facts.is_none_or(|f| f.tracks > 0);

    let (src, st) = (&app.pages.genre_tracks, &app.genre_table);
    let rows = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let (top, vh) = st.row_window.get();
    let shown = row_range(top, vh, f32::from(p.px(TABLE_ROW_H)), rows);
    let (listing, genre) = (Listing::Tracks(st.to_query()), name.to_owned());
    after_render(cx, move |pages, cx| {
        pages.genre_tracks.set_listing(listing);
        pages.genre_tracks.want(shown.start as u64..shown.end as u64, cx);
        pages.want_genre_facts(&genre, cols, cx);
    });

    let hero = genre_hero(app, name, facts, has_tracks, p, cx);
    let bio_block = genre_bio_block(app, name, has_tracks, p, cx);

    let mut page = div().relative().w_full().pb(p.px(36.0)).flex().flex_col().gap(p.px(22.0)).child(hero).child(bio_block);

    if has_tracks {
        let (cur_id, is_live) = (app.current_track().map(|t| t.id.clone()).unwrap_or_default(), app.is_playing());
        let heading = |text: &str| div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(text.to_string());

        // Placeholder-album tracks ("Local Library") form no album, so the section can be empty.
        if let Some(facts) = facts.filter(|f| !f.cards.is_empty()) {
            let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
            let card_h = app.layout.album_card_h(cols, gap);
            let mut cards: Vec<AnyElement> = facts
                .cards
                .iter()
                .take(cols)
                .enumerate()
                .map(|(c_idx, a)| {
                    let card = AlbumCardData {
                        key: a.key.clone(),
                        lead_id: a.lead.id.clone(),
                        album: a.lead.album.clone(),
                        artist: a.lead.artist.clone(),
                        cover_path: a.lead.cover_path.clone(),
                        track_ids: a.track_ids.clone(),
                    };
                    render_album_card((0, c_idx), card_h, &card, (&cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx)
                })
                .collect();
            cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
            page = page.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(p.px(12.0))
                    .child(heading(t(loc, "nav.albums")))
                    .child(div().w_full().flex().gap(p.px(gap)).children(cards)),
            );
        }

        // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
        let track_rows = render_page_table_rows(TableScope::Genre, rows, |n| src.row(n as u64).map(|tr| (tr, None)), app, p, cx);
        page = page.child(
            div().flex().flex_col().gap(p.px(10.0)).child(heading(t(loc, "nav.tracks"))).child(
                div()
                    .flex()
                    .flex_col()
                    .child(render_tracks_toolbar(TableScope::Genre, app, p, cx))
                    .child(render_table_header(TableScope::Genre, app, p, cx))
                    .when(src.is_empty(), |el| el.child(crate::tracks::table_row::render_filtered_empty(TableScope::Genre, app, p, cx)))
                    .child(track_rows),
            ),
        );
        if app.genre_table.popover.is_some() {
            let backdrop = div().id("genre-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.genre_table.close_popovers();
                    cx.notify();
                }),
            );
            page = page.child(deferred(backdrop).with_priority(2));
        }
    } else {
        page = page.child(
            div()
                .w_full()
                .max_w(p.px(860.0))
                .p(p.px(20.0))
                .rounded(p.r(12.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(14.0))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.muted).child(tf(
                    loc,
                    "genres.empty_hint",
                    &[("name", name)],
                )))
                .child(
                    div()
                        .id("genre-empty-import")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("folder", 14.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.import_cta")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.import_library_folders(cx);
                        })),
                ),
        );
    }

    page.into_any_element()
}
