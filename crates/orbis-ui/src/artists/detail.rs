mod hero;

use super::state::ArtistIndexGroup;
use crate::album_card::render_album_card;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::page_rows::windowed_rows;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use orbis_types::ListenLaterKind;

pub(crate) fn render_artist_detail(app: &OrbisApp, grp: &ArtistIndexGroup, all: &[ArtistIndexGroup], p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let meta = app.engine_ui.meta.artist_meta.get(&grp.key);
    let busy = app.engine_ui.meta.busy_artists.contains(&grp.key);
    let page = app.detail_page(&format!("artist:{}", grp.key), &grp.tracks);
    let lead = &app.tracks[grp.lead];
    let (track_ids, track_ids_shuf) = (page.ids.clone(), page.ids.clone());
    let seed_id = lead.id.clone();
    let (play_lbl, shuf_lbl) = (grp.name.clone(), grp.name.clone());

    let header_card = hero::render_artist_hero(app, grp, meta, busy, page.total_secs, lead.cover_path.as_deref(), p, cx);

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
    let liked = page.any_liked;
    let in_later = app.is_in_listen_later(ListenLaterKind::Artist, &grp.name.trim().to_lowercase());
    let (lead_like, lead_pl, later_name) = (lead.id.clone(), lead.id.clone(), grp.name.clone());
    let rm_ids = page.ids.clone();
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
            move |this| this.start_queue(track_ids.to_vec(), 0, play_lbl.clone(), None),
            move |this| this.start_shuffled_queue(track_ids_shuf.to_vec(), shuf_lbl.clone(), None),
            cx,
        ))
        .child(
            icon_btn("art-detail-like", if liked { "heart-fill" } else { "heart" }, liked)
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_like);
                    cx.notify();
                })),
        )
        .child(
            icon_btn("art-detail-later", "clock-check", in_later)
                .icon_tip(t(loc, if in_later { "later.remove_artist" } else { "later.add_artist" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_artist(&later_name);
                    cx.notify();
                })),
        )
        .child(icon_btn("art-detail-pl", "plus", false).icon_tip(t(loc, "modal.add_to_playlist"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.modal = Some(ModalKind::AddToPlaylist(lead_pl.clone()));
            cx.notify();
        })))
        .child(icon_btn("art-detail-radio", "radio", false).icon_tip(t(loc, "tracks.orbit_radio"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            cx.notify();
        })))
        .child(crate::popover_menu::detail_menu(
            app,
            "art-detail-more",
            40.0,
            false,
            lead.audio_path.clone(),
            t(loc, "library.remove_artist").into(),
            rm_ids,
            Vec::new(),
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
        .child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::artist_key(&grp.key), 16.0, p, cx)));
    let header_card = div().relative().pb(p.px(18.0)).child(header_card).child(crate::view_controls::render_hero_tab_pill(
        "art",
        [t(loc, "artists.tab_overview"), t(loc, "artists.about")],
        about_tab,
        p,
        |this, about| this.artists_view.about_tab = about,
        cx,
    ));

    let profile_section = match meta {
        Some(m) => super::profile::render_profile(app, m, all, p, cx),
        None => super::profile::render_profile_cta(busy, loc, p),
    };

    let albums = &page.albums;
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
                let card = a.card(&app.tracks, |lead| format!("{} · {}-bit", lead.format, lead.bit_depth));
                render_album_card((r_idx, c_idx), card_h, &card, (cur_id, is_live), app.rating(&crate::rating::album_key(&card.key)), p, cx)
            })
            .collect();
        items.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(items).into_any_element()
    });

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let table_rows = app.table_rows(&app.artists_view.table);
    let track_rows =
        render_page_table_rows(TableScope::Artist, table_rows.len(), |n| table_rows.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);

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
                div().flex().flex_col().gap(p.px(10.0)).child(heading(t(loc, "nav.tracks"))).child(
                    div()
                        .flex()
                        .flex_col()
                        .child(render_tracks_toolbar(TableScope::Artist, app, p, cx))
                        .child(render_table_header(TableScope::Artist, app, p, cx))
                        .child(track_rows),
                ),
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
                        cx.notify();
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
