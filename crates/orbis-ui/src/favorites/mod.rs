mod albums;
mod empty;
mod header;
#[cfg(test)]
mod oracle_tests;
mod sections;
mod state;

pub use state::{FavoritesViewState, format_total_duration};

use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::TableScope;
use crate::tracks::page_rows::{self, render_page_table_rows};
use crate::tracks::table_header::render_table_header;
use albums::render_albums_section;
use empty::{render_empty_filtered, render_empty_tab, render_empty_vault};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use header::{render_favorites_collage, render_favorites_header, render_favorites_toolbar};
use orbis_types::Mix;
use orbis_types::library_query::Listing;
use sections::render_mixes_section;
use state::{FavoritesTab, liked_all};

impl OrbisApp {
    pub fn queue_all_favorites(&mut self) {
        let loc = self.session.locale;
        let query = liked_all();
        let n = self.pages.summary(&query).map_or(self.session.liked.len() as u64, |s| s.count);
        if n == 0 {
            return;
        }
        self.queue_edit(orbis_types::QueueEdit::AppendQuery { query });
        self.persist();
        self.toast_success(tf(loc, "tracks.queued_all", &[("n", &n.to_string())]));
    }

    /// Plays the liked-tracks table as shown (its sort and column searches) from its listing; shuffle (when on) still
    /// starts on the first row.
    pub fn play_favorites(&mut self, shuffle: bool) {
        if self.pages.favorites.total().unwrap_or(0) == 0 {
            return;
        }
        let first = self.pages.favorites.row(0).map(|tr| tr.id.clone()).filter(|_| self.session.shuffle && !shuffle);
        let (query, source) = (self.favorites_view.table.to_query(), t(self.session.locale, "nav.favorites").to_string());
        self.start_query_queue(query, first, shuffle, source);
    }

    pub fn play_from_favorites(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let (query, source) = (self.favorites_view.table.to_query(), t(self.session.locale, "nav.favorites").to_string());
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }

    pub fn save_favorites_as_playlist(&mut self) {
        let loc = self.session.locale;
        // Removing a track unlikes it, so every liked id is in the library.
        let songs: Vec<String> = self.session.liked.iter().rev().cloned().collect();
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

pub fn render_favorites_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let q = st.filter.trim().to_lowercase();

    // Sizes, covers and artists come from one catalog read per change; the table and the albums page from their listings.
    let all = liked_all();
    let summary = app.pages.summary(&all);
    let (n_tracks, n_albums, total_secs) = summary.map_or((app.session.liked.len() as u64, 0, 0.0), |s| (s.count, s.albums, s.secs));
    let src = &app.pages.favorites;
    let table_n = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let row_cap = st.visible_cap();
    let shown = table_n.min(row_cap);
    let (top, vh) = st.table.row_window.get();
    let window = page_rows::row_range(top, vh, f32::from(p.px(page_rows::TABLE_ROW_H)), shown);
    let (table_query, albums_tab) = (st.table.to_query(), st.tab == FavoritesTab::Albums);
    let albums_filter = q.clone();
    after_render(cx, move |pages, cx| {
        pages.favorites.set_listing(Listing::Tracks(table_query));
        pages.favorites.want(window.start as u64..window.end as u64, cx);
        pages.want_summary(all, cx);
        if albums_tab {
            pages.user.liked_albums.set_listing(Listing::LikedAlbums(albums_filter));
            pages.user.liked_albums.want(0..0, cx);
        }
    });
    let all_saved_mixes: Vec<(usize, &Mix)> =
        app.session.saved_mix_keys.iter().filter_map(|k| app.mixes.iter().enumerate().find(|(_, m)| &m.key == k)).collect();
    let saved_mixes: Vec<(usize, &Mix)> = all_saved_mixes
        .iter()
        .copied()
        .filter(|(_, m)| q.is_empty() || m.first.to_lowercase().contains(&q) || m.last.to_lowercase().contains(&q) || m.genre.to_lowercase().contains(&q))
        .collect();

    let vault_empty = n_tracks == 0 && all_saved_mixes.is_empty();

    let mut page = div().relative().w_full().pb(p.px(36.0)).flex().flex_col().child(render_favorites_header(
        app,
        table_n > 0,
        n_tracks as usize,
        all_saved_mixes.len(),
        total_secs,
        p,
        cx,
    ));

    if vault_empty {
        return page.child(render_empty_vault(app, p, cx)).into_any_element();
    }

    page = page.child(render_favorites_collage(app, summary, p, cx)).child(render_favorites_toolbar(
        app,
        (n_tracks as usize, n_albums as usize, all_saved_mixes.len()),
        p,
        cx,
    ));

    // Same table as the Tracks page (header, rows, hover bar); rows capped with "show more" since this page scrolls as a whole.
    let render_fav_table = |cx: &mut Context<'_, OrbisApp>| {
        let remaining = table_n.saturating_sub(shown);
        // Rows not read yet draw a placeholder of the same height.
        let rows = render_page_table_rows(TableScope::Favorites, shown, |n| src.row(n as u64).map(|tr| (tr, None)), app, p, cx);
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(render_table_header(TableScope::Favorites, app, p, cx))
            .when(src.is_empty(), |el| el.child(render_empty_filtered(app, p, cx)))
            .child(rows)
            .when(remaining > 0, |el| {
                let n = remaining.to_string();
                el.child(
                    div()
                        .id("favs-show-more")
                        .mt(p.px(12.0))
                        .h(p.px(34.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(tf(loc, "common.show_more", &[("n", &n)]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.favorites_view.visible_limit = this.favorites_view.visible_cap() + 100;
                            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
                        })),
                )
            })
    };

    match st.tab {
        FavoritesTab::All => {
            if n_tracks == 0 && saved_mixes.is_empty() {
                page = page.child(render_empty_filtered(app, p, cx));
            } else {
                if !saved_mixes.is_empty() {
                    page = page.child(render_mixes_section(app, &saved_mixes, true, p, cx));
                }
                if n_tracks > 0 {
                    let rows_box = render_fav_table(cx);
                    page = page.child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .when(!saved_mixes.is_empty(), |el| {
                                el.child(
                                    div()
                                        .mb(p.px(8.0))
                                        .text_size(p.text(11.6))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.muted)
                                        .child(t(loc, "favs.loved_tracks").to_uppercase()),
                                )
                            })
                            .child(rows_box),
                    );
                }
            }
        }
        FavoritesTab::Tracks => {
            if n_tracks == 0 {
                page = page.child(render_empty_tab(app, "favs.no_tracks", p, cx));
            } else {
                page = page.child(render_fav_table(cx));
            }
        }
        FavoritesTab::Albums => {
            let albums = &app.pages.user.liked_albums;
            if albums.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_albums", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_albums_section(app, p, cx));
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
        let backdrop = div().id("favs-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.favorites_view.table.close_popovers();
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
            }),
        );
        page = page.child(deferred(backdrop).with_priority(2));
    }
    page.into_any_element()
}
