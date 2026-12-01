mod empty;
mod header;
mod sections;
mod state;

pub use state::{FavoritesViewState, format_total_duration};

use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use empty::{render_empty_filtered, render_empty_tab, render_empty_vault};
use crate::tracks::TableScope;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::tracks::page_rows::render_page_table_rows;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use header::{render_favorites_collage, render_favorites_header, render_favorites_toolbar};
use orbis_types::Mix;
use sections::{render_albums_section, render_mixes_section};
use state::{FavoritesTab, collect_favorite_albums, collect_favorite_tracks};

impl OrbisApp {
    pub fn queue_all_favorites(&mut self) {
        let loc = self.session.locale;
        let ids: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len().to_string();
        self.queue_edit(orbis_types::QueueEdit::Append { ids });
        self.persist();
        self.toast_success(tf(loc, "tracks.queued_all", &[("n", &n)]));
    }

    /// Ids of the liked-tracks table as shown (its sort and column filters); built on click.
    pub fn favorites_visible_ids(&self) -> Vec<String> {
        let rows = self.favorites_view.table.visible_indices(&self.tracks, self.tracks_rev, &self.session.liked, &self.session.ratings, &self.session.play_counts);
        rows.iter().filter_map(|&i| self.tracks.get(i)).map(|t| t.id.clone()).collect()
    }

    pub fn play_from_favorites(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = self
            .favorites_view
            .table
            .filter_and_sort(&self.tracks, self.tracks_rev, &self.session.liked, &self.session.ratings, &self.session.play_counts)
            .into_iter()
            .map(|(_, tr)| tr.id.clone())
            .collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let source = t(self.session.locale, "nav.favorites").to_string();
        self.start_queue(ids, pos, source, None);
    }

    pub fn save_favorites_as_playlist(&mut self) {
        let loc = self.session.locale;
        let songs: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if songs.is_empty() {
            return;
        }
        let name = format!("{} #{}", t(loc, "nav.favorites"), self.session.playlists.len() + 1);
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(orbis_types::Playlist { key, name: name.clone(), songs, smart: None });
        self.mark_persist_dirty();
        self.toast_success(tf(loc, "queue.toast_saved_playlist", &[("name", &name)]));
    }
}

pub fn render_favorites_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let q = st.filter.trim().to_lowercase();

    // Liked tracks and albums are built once per catalog edit, like and filter, not per frame.
    let key = (crate::tracks::TracksViewState::tracks_fingerprint(&app.tracks, app.tracks_rev), app.liked_rev, app.session.liked.len());
    let fav_idx = st.tracks_cache.get(key, || collect_favorite_tracks(&app.tracks, &app.track_index, &app.session.liked, ""));
    let all_fav_tracks: Vec<&orbis_types::Track> = fav_idx.iter().map(|&i| &app.tracks[i]).collect();
    let table_rows = st.table.visible_indices(&app.tracks, app.tracks_rev, &app.session.liked, &app.session.ratings, &app.session.play_counts);
    let all_fav_albums = st.albums_cache.get(key, || collect_favorite_albums(&app.tracks, &fav_idx));
    let fav_albums = (!q.is_empty()).then(|| {
        st.filtered_albums_cache.get((key, &q), || {
            collect_favorite_albums(&app.tracks, &collect_favorite_tracks(&app.tracks, &app.track_index, &app.session.liked, &st.filter))
        })
    });
    let shown_albums: &[_] = fav_albums.as_deref().unwrap_or(&all_fav_albums);
    let all_saved_mixes: Vec<(usize, &Mix)> = app
        .session
        .saved_mix_keys
        .iter()
        .filter_map(|k| app.mixes.iter().enumerate().find(|(_, m)| &m.key == k))
        .collect();
    let saved_mixes: Vec<(usize, &Mix)> = all_saved_mixes
        .iter()
        .copied()
        .filter(|(_, m)| {
            q.is_empty()
                || m.first.to_lowercase().contains(&q)
                || m.last.to_lowercase().contains(&q)
                || m.genre.to_lowercase().contains(&q)
        })
        .collect();

    let total_secs: f64 = all_fav_tracks.iter().map(|t| t.duration).sum();

    let vault_empty = all_fav_tracks.is_empty() && all_saved_mixes.is_empty();

    let mut page = div()
        .relative().w_full().pb(p.px(36.0)).flex().flex_col()
        .child(render_favorites_header(app, !table_rows.is_empty(), all_fav_tracks.len(), all_saved_mixes.len(), total_secs, p, cx));

    if vault_empty {
        return page.child(render_empty_vault(app, p, cx)).into_any_element();
    }

    page = page
        .child(render_favorites_collage(app, &all_fav_tracks, p, cx))
        .child(render_favorites_toolbar(app, (all_fav_tracks.len(), all_fav_albums.len(), all_saved_mixes.len()), p, cx));

    let row_cap = st.visible_cap();
    // Same table as the Tracks page (header, rows, hover bar); rows capped with "show more" since this page scrolls as a whole.
    let render_fav_table = |cx: &mut Context<OrbisApp>| {
        let shown = table_rows.len().min(row_cap);
        let remaining = table_rows.len().saturating_sub(shown);
        let rows = render_page_table_rows(TableScope::Favorites, shown, |n| table_rows.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);
        div()
            .w_full().flex().flex_col()
            .child(render_tracks_toolbar(TableScope::Favorites, app, p, cx)).child(render_table_header(TableScope::Favorites, app, p, cx))
            .when(table_rows.is_empty(), |el| el.child(render_empty_filtered(app, p, cx)))
            .child(rows)
            .when(remaining > 0, |el| {
                let n = remaining.to_string();
                el.child(
                    div()
                        .id("favs-show-more")
                        .mt(p.px(12.0)).h(p.px(34.0)).px(p.px(16.0)).rounded(p.r(999.0))
                        .bg(p.card).border(p.bw()).border_color(p.edge)
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
                        .child(tf(loc, "common.show_more", &[("n", &n)]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.favorites_view.visible_limit = this.favorites_view.visible_cap() + 100;
                            cx.notify();
                        })),
                )
            })
    };

    match st.tab {
        FavoritesTab::All => {
            if all_fav_tracks.is_empty() && saved_mixes.is_empty() {
                page = page.child(render_empty_filtered(app, p, cx));
            } else {
                if !saved_mixes.is_empty() {
                    page = page.child(render_mixes_section(app, &saved_mixes, true, p, cx));
                }
                if !all_fav_tracks.is_empty() {
                    let rows_box = render_fav_table(cx);
                    page = page.child(
                        div().w_full().flex().flex_col()
                            .when(!saved_mixes.is_empty(), |el| {
                                el.child(div().mb(p.px(8.0)).text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "favs.loved_tracks").to_uppercase()))
                            })
                            .child(rows_box),
                    );
                }
            }
        }
        FavoritesTab::Tracks => {
            if all_fav_tracks.is_empty() {
                page = page.child(render_empty_tab(app, "favs.no_tracks", p, cx));
            } else {
                page = page.child(render_fav_table(cx));
            }
        }
        FavoritesTab::Albums => {
            if shown_albums.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_albums", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_albums_section(app, shown_albums, p, cx));
            }
        }
        FavoritesTab::Mixes => {
            if saved_mixes.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_mixes", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_mixes_section(app, &saved_mixes, false, p, cx));
            }
        }
    }

    if st.table.popover.is_some() {
        let backdrop = div()
            .id("favs-popover-backdrop").block_mouse_except_scroll()
            .absolute().inset_0()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.favorites_view.table.close_popovers();
                cx.notify();
            }));
        page = page.child(deferred(backdrop).with_priority(2));
    }
    page.into_any_element()
}
