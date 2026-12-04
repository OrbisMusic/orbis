mod editions;
mod hero;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::AlbumGroup;
use crate::library_view::{after_render, album_tracks_query};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::{TABLE_ROW_H, render_page_table_rows, row_range};
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*};
use orbis_types::ListenLaterKind;
use orbis_types::library_query::Listing;

/// Tracks the album page reads at most for its hero, Play and Remove.
// shortcut: albums and box sets stay far below this; sum the hero's figures in SQL if a bigger cluster shows up.
const MAX_ALBUM_TRACKS: u64 = 2_048;

impl OrbisApp {
    /// Plays `track_id` within the album page table's current sort and column filters.
    pub fn play_from_album_table(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let source = self.track_by_id(track_id).map(|t| t.album.clone()).unwrap_or_default();
        self.start_query_queue(self.album_table.to_query(), Some(track_id.to_string()), false, source);
    }
}

/// The page of album edition `key`, read from the catalog: `None` when the library has no such album (the grid shows
/// instead), an empty page while its tracks are read.
pub fn render_album_detail(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let src = &app.pages.album;
    let n = src.total().unwrap_or(0).min(MAX_ALBUM_TRACKS);
    let table_n = usize::try_from(app.pages.album_tracks.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let (top, vh) = app.album_table.row_window.get();
    let shown = row_range(top, vh, f32::from(p.px(TABLE_ROW_H)), table_n);
    let (album, table) = (Listing::Tracks(album_tracks_query(key)), Listing::Tracks(app.album_table.to_query()));
    after_render(cx, move |pages, cx| {
        pages.album.set_listing(album);
        pages.album.want(0..n, cx);
        pages.album_tracks.set_listing(table);
        pages.album_tracks.want(shown.start as u64..shown.end as u64, cx);
    });
    if src.is_empty() {
        return None;
    }
    // Every track read, and of this album (a previous album's rows stay until the new ones land).
    let tracks: Option<Vec<_>> = (0..n).map(|i| src.row(i)).collect();
    let Some(tracks) = tracks.filter(|t| t.first().is_some_and(|lead| lead.cluster_key() == key)) else {
        return Some(div().id("albums-page").into_any_element());
    };
    if !tracks[0].has_album() {
        return None; // an untagged single's key: not an album
    }
    let grp = AlbumGroup { key: key.to_string(), lead: tracks[0], tracks };
    Some(render_album_page(app, &grp, table_n, p, cx))
}

fn render_album_page(app: &OrbisApp, grp: &AlbumGroup<'_>, table_n: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let lead = grp.lead;
    let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let rm_ids = album_ids.clone();
    let graph_section = crate::graph_credits_panel::render_album_graph_section(app, &lead.artist, &lead.album, &album_ids, p, cx);
    let (alb_play, alb_shuf) = (lead.album.clone(), lead.album.clone());
    let (key_play, key_shuf, lead_play, key_tags, alb_tags) = (grp.key.clone(), grp.key.clone(), lead.id.clone(), grp.key.clone(), lead.album.clone());
    let (key_menu_tags, alb_menu_tags) = (grp.key.clone(), lead.album.clone());
    let lead_id_like = lead.id.clone();
    let lead_id_pl = lead.id.clone();
    let liked = {
        let set = app.liked_set();
        grp.tracks.iter().any(|t| set.contains(&t.id))
    };
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &grp.key);
    let (later_key, later_alb, later_art) = (grp.key.clone(), lead.album.clone(), lead.artist.clone());
    let cluster_key = lead.cluster_key();
    let ai_meta_section = crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);

    let edition_pills = editions::render_edition_pills(app, &cluster_key, p, cx);
    let hero = hero::render_album_hero(app, grp, &cluster_key, edition_pills, p, cx);

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let table = &app.pages.album_tracks;
    let rows = render_page_table_rows(TableScope::Album, table_n, |n| table.row(n as u64).map(|tr| (tr, None)), app, p, cx);

    // Borderless round icon button for the action bar (Spotify-style).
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

    let has_about = ai_meta_section.is_some() || graph_section.is_some();
    // Same "Sources: …" footer as the artist About tab.
    let sources_footer = app.engine_ui.meta.album_meta.get(&cluster_key).and_then(|m| {
        let sources: Vec<&str> = [m.online_source.as_deref(), Some(m.generated_by.as_str())].into_iter().flatten().filter(|s| !s.is_empty()).collect();
        (!sources.is_empty()).then(|| div().text_size(p.text(11.0)).text_color(p.muted).child(tf(loc, "artists.sources", &[("sources", &sources.join(" · "))])))
    });
    let about_tab = has_about && app.album_about.as_deref() == Some(grp.key.as_str());
    let about_key = grp.key.clone();
    let action_btns = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(12.0))
        .child(render_play_shuffle_pill(
            "alb-detail",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            true,
            p,
            move |this| this.start_query_queue(album_tracks_query(&key_play), Some(lead_play.clone()), false, alb_play.clone()),
            move |this| this.start_query_queue(album_tracks_query(&key_shuf), None, true, alb_shuf.clone()),
            cx,
        ))
        .child(
            icon_btn("alb-detail-like", if liked { "heart-fill" } else { "heart" }, liked)
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_id_like);
                    this.invalidate_each([crate::region_views::Dirty::Track, crate::region_views::Dirty::Library], cx);
                })),
        )
        .child(
            icon_btn("alb-detail-later", "clock-check", in_later)
                .icon_tip(t(loc, if in_later { "later.remove_track" } else { "later.add_track" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_album(&later_key, &later_alb, &later_art);
                    this.invalidate(crate::region_views::Dirty::Library, cx);
                })),
        )
        .child(icon_btn("alb-detail-pl", "plus", false).icon_tip(t(loc, "modal.add_to_playlist"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.modal = Some(ModalKind::AddToPlaylist(lead_id_pl.clone()));
            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
        })))
        .child(icon_btn("alb-detail-tags", "tag", false).icon_tip(t(loc, "tags.edit_tags"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.open_tag_inspector(Some(orbis_types::TagTarget::Album { cluster_key: key_tags.clone() }), alb_tags.clone(), cx);
        })))
        .child(crate::popover_menu::detail_menu(
            app,
            "alb-detail-more",
            40.0,
            false,
            lead.audio_path.clone(),
            t(loc, "library.remove_album").into(),
            rm_ids.into(),
            vec![crate::popover_menu::menu_item(
                "alb-detail-more-tags",
                "tag",
                t(loc, "tags.edit_tags"),
                false,
                p,
                move |a, cx| {
                    a.detail_menu = None;
                    a.open_tag_inspector(Some(orbis_types::TagTarget::Album { cluster_key: key_menu_tags.clone() }), alb_menu_tags.clone(), cx);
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
        .child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::album_key(&grp.key), 16.0, p, cx)));
    let hero = div().relative().child(hero).when(has_about, |el| {
        el.pb(p.px(18.0)).child(crate::view_controls::render_hero_tab_pill(
            "alb",
            [t(loc, "nav.tracks"), t(loc, "artists.about")],
            about_tab,
            p,
            move |this, about| this.album_about = about.then(|| about_key.clone()),
            cx,
        ))
    });

    // Tracks tab: the table; About tab: the long-form dossier and credits.
    div()
        .relative()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(hero))
        .child(action_bar)
        // No w_full: a % width collapsed the table to its content width on tall pages; column stretch fills instead.
        .when(!about_tab, |el| el.child(div().flex().flex_col().child(render_table_header(TableScope::Album, app, p, cx)).child(rows)))
        .when(about_tab, |el| el.when_some(ai_meta_section, |el, sec| el.child(sec)).when_some(graph_section, |el, sec| el.child(sec)).children(sources_footer))
        .when(app.album_table.popover.is_some(), |el| {
            el.child(
                deferred(div().id("album-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.album_table.close_popovers();
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Albums)), cx);
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
