mod hero;

use super::grid::render_missing_artist_fallback;
use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_view::{after_render, artist_tracks_query};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::{TABLE_ROW_H, render_page_table_rows, row_range, windowed_rows};
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use orbis_types::ListenLaterKind;
use orbis_types::library_query::{LibraryQuery, Listing};
use std::sync::Arc;

pub(crate) fn render_artist_detail(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // The tracks table is a listing of this artist; the page itself is one read, repeated after a catalog change.
    let (table, src) = (&app.artists_view.table, &app.pages.artist_tracks);
    let rows = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let (top, vh) = table.row_window.get();
    let shown = row_range(top, vh, f32::from(p.px(TABLE_ROW_H)), rows);
    let (query, page_key) = (LibraryQuery { artist_key: Some(key.to_string()), ..table.to_query() }, key.to_string());
    after_render(cx, move |pages, cx| {
        pages.want_artist_detail(&page_key, cx);
        pages.artist_tracks.set_listing(Listing::Tracks(query));
        pages.artist_tracks.want(shown.start as u64..shown.end as u64, cx);
    });
    let grp = match app.pages.artist_detail(key) {
        Some(Some(grp)) => grp,
        Some(None) => return render_missing_artist_fallback(loc, p, cx),
        None => return div().id("artist-loading").w_full().into_any_element(),
    };
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let meta = app.engine_ui.meta.artist_meta.get(key);
    let busy = app.engine_ui.meta.busy_artists.contains(key);
    let lead = &grp.lead;
    let (play_key, shuf_key) = (key.to_string(), key.to_string());
    let (first_id, seed_id) = (grp.ids.first().cloned(), lead.id.clone());
    let (play_lbl, shuf_lbl) = (grp.name.clone(), grp.name.clone());

    let header_card = hero::render_artist_hero(app, key, grp, meta, busy, p, cx);

    // Same action bar as the album page: one big play, then borderless icon actions.
    let icon_btn = |id: &'static str, icon: &'static str, on: bool| {
        div()
            .id(id)
            .size(p.px(40.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(icon, 20.0 * p.m.zoom, if on { p.accent } else { p.subtle }))
    };
    let about_tab = app.artists_view.about_tab;
    // Same actions as the album page; like / playlist act on the lead track there too.
    let liked = grp.any_liked;
    let in_later = app.is_in_listen_later(ListenLaterKind::Artist, &grp.name.trim().to_lowercase());
    let (lead_like, lead_pl, later_name) = (lead.id.clone(), lead.id.clone(), grp.name.clone());
    let (key_tags, name_tags, key_menu_tags, name_menu_tags) = (key.to_string(), grp.name.clone(), key.to_string(), grp.name.clone());
    let rm_ids = Arc::clone(&grp.ids);
    let action_btns = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(12.0))
        .child(render_play_shuffle_pill(
            "art-detail",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            true,
            p,
            // Play keeps the first track as the shuffle's anchor, as the id list did.
            move |this| this.start_query_queue(artist_tracks_query(&play_key), first_id.clone(), false, play_lbl.clone()),
            move |this| this.start_query_queue(artist_tracks_query(&shuf_key), None, true, shuf_lbl.clone()),
            cx,
        ))
        .child(
            icon_btn("art-detail-like", if liked { "heart-fill" } else { "heart" }, liked)
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_like);
                    this.invalidate_each([crate::region_views::Dirty::Track, crate::region_views::Dirty::Library], cx);
                })),
        )
        .child(
            icon_btn("art-detail-later", "clock-check", in_later)
                .icon_tip(t(loc, if in_later { "later.remove_artist" } else { "later.add_artist" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_artist(&later_name);
                    this.invalidate(crate::region_views::Dirty::Library, cx);
                })),
        )
        .child(icon_btn("art-detail-pl", "plus", false).icon_tip(t(loc, "modal.add_to_playlist"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.modal = Some(ModalKind::AddToPlaylist(lead_pl.clone()));
            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
        })))
        .child(icon_btn("art-detail-radio", "radio", false).icon_tip(t(loc, "tracks.orbit_radio"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            this.invalidate(crate::region_views::Dirty::Queue, cx);
        })))
        .child(icon_btn("art-detail-tags", "tag", false).icon_tip(t(loc, "tags.edit_tags"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.open_tag_inspector(Some(orbis_types::TagTarget::Artist { artist_key: key_tags.clone() }), name_tags.clone(), cx);
        })))
        .child(crate::popover_menu::detail_menu(
            app,
            "art-detail-more",
            40.0,
            false,
            lead.audio_path.clone(),
            t(loc, "library.remove_artist").into(),
            rm_ids,
            vec![crate::popover_menu::menu_item(
                "art-detail-more-tags",
                "tag",
                t(loc, "tags.edit_tags"),
                false,
                p,
                move |a, cx| {
                    a.detail_menu = None;
                    a.open_tag_inspector(Some(orbis_types::TagTarget::Artist { artist_key: key_menu_tags.clone() }), name_menu_tags.clone(), cx);
                },
                cx,
            )],
            p,
            cx,
        ));
    // flex_1 left group instead of ml_auto: auto margins in a wrapping row left the rating short of the edge.
    let action_bar = div()
        .pl(p.px(8.0))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(action_btns.flex_1().min_w(p.px(0.0)))
        .child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::artist_key(key), 16.0, p, cx)));
    let header_card = div().relative().pb(p.px(18.0)).child(header_card).child(crate::view_controls::render_hero_tab_pill(
        "art",
        [t(loc, "artists.tab_overview"), t(loc, "artists.about")],
        about_tab,
        p,
        |this, about| this.artists_view.about_tab = about,
        cx,
    ));

    let profile_section = match meta {
        Some(m) => super::profile::render_profile(app, m, p, cx),
        None => super::profile::render_profile_cta(busy, loc, p),
    };

    let albums = &grp.albums;
    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);
    // Same row height as the Albums grid, so a prolific artist's discography windows the same way.
    let row_h = p.px(card_h + 44.0) + p.text((13.8 + 12.2) * 1.618);
    let album_rows = windowed_rows(&app.artists_view.albums_window, albums.len().div_ceil(cols), row_h, |r_idx| {
        let mut items: Vec<AnyElement> = albums[r_idx * cols..((r_idx + 1) * cols).min(albums.len())]
            .iter()
            .enumerate()
            .map(|(c_idx, a)| {
                let card = AlbumCardData {
                    key: a.key.clone(),
                    lead_id: a.lead.id.clone(),
                    album: a.lead.album.clone(),
                    artist: format!("{} · {}-bit", a.lead.format, a.lead.bit_depth),
                    cover_path: a.lead.cover_path.clone(),
                    track_ids: Arc::clone(&a.ids),
                };
                render_album_card((r_idx, c_idx), card_h, &card, (cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx)
            })
            .collect();
        items.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(items).into_any_element()
    });

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    // Rows not read yet draw a placeholder of the same height.
    let track_rows = render_page_table_rows(TableScope::Artist, rows, |n| src.row(n as u64).map(|tr| (tr, None)), app, p, cx);

    let heading = |text: &str| div().text_size(p.text(22.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(text.to_string());
    // Overview tab: tracks then discography; About tab: the long-form profile.
    div()
        .relative()
        .w_full()
        .min_w(p.px(0.0))
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(28.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).flex().flex_col().gap(p.px(18.0)).child(header_card).child(action_bar))
        .when(about_tab, |el| el.child(profile_section))
        .when(!about_tab, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(10.0))
                    .child(heading(t(loc, "nav.tracks")))
                    .child(div().flex().flex_col().child(render_table_header(TableScope::Artist, app, p, cx)).child(track_rows)),
            )
        })
        .when(!about_tab && !albums.is_empty(), |el| {
            el.child(div().w_full().flex().flex_col().gap(p.px(14.0)).child(heading(t(loc, "artists.albums_section"))).child(album_rows))
        })
        .when(app.artists_view.table.popover.is_some(), |el| {
            el.child(
                deferred(div().id("artist-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.artists_view.table.close_popovers();
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
