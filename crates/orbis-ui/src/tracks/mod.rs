mod detail;
mod detail_tabs;
mod filter_sort;
mod focus;
mod header;
pub(crate) mod hover_actions;
#[cfg(test)]
mod oracle_tests;
pub(crate) mod page_rows;
mod popover;
#[cfg(test)]
pub(crate) mod query_equivalence_tests;
pub mod state;
pub(crate) mod table_header;
pub(crate) mod table_row;

pub use state::{TableScope, TrackDetailTab, TrackFilterColumn, TrackSortColumn, TracksPopover, TracksViewState};

use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
pub use filter_sort::{InputRevs, PlayCounts, play_count};
use focus::render_focus_panel;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, deferred, div, prelude::*};
use header::render_tracks_header;
pub use header::render_tracks_toolbar;
use orbis_types::library_query::Listing;
use table_header::render_table_header;
use table_row::render_empty_state;

impl OrbisApp {
    /// The rows `table` shows (positions in `tracks`), cached on revisions instead of the liked / stats maps.
    pub fn table_rows(&self, table: &TracksViewState) -> std::sync::Arc<Vec<usize>> {
        let revs = InputRevs { liked: (self.liked_rev, self.session.liked.len()), stats: self.stats_rev };
        table.visible_indices_at(&self.tracks, self.tracks_rev, &self.session.liked, &self.session.ratings, &self.session.play_counts, revs)
    }

    pub fn table_view(&self, scope: TableScope) -> &TracksViewState {
        match scope {
            TableScope::Library => &self.tracks_view,
            TableScope::Favorites => &self.favorites_view.table,
            TableScope::Artist => &self.artists_view.table,
            TableScope::Album => &self.album_table,
            TableScope::Genre => &self.genre_table,
            TableScope::Playlist => &self.playlist_table,
            TableScope::Mix => &self.mix_table,
        }
    }

    pub fn table_view_mut(&mut self, scope: TableScope) -> &mut TracksViewState {
        match scope {
            TableScope::Library => &mut self.tracks_view,
            TableScope::Favorites => &mut self.favorites_view.table,
            TableScope::Artist => &mut self.artists_view.table,
            TableScope::Album => &mut self.album_table,
            TableScope::Genre => &mut self.genre_table,
            TableScope::Playlist => &mut self.playlist_table,
            TableScope::Mix => &mut self.mix_table,
        }
    }

    /// The tracks table on the page being shown (column search typing, Esc), if it has one.
    pub fn page_table_mut(&mut self) -> Option<&mut TracksViewState> {
        let scope = match self.nav {
            ActiveNav::Tracks => TableScope::Library,
            ActiveNav::Favorites => TableScope::Favorites,
            ActiveNav::Artists if self.artists_view.selected_artist.is_some() => TableScope::Artist,
            ActiveNav::Albums if self.selected_album.is_some() => TableScope::Album,
            ActiveNav::Genres if self.selected_genre.is_some() => TableScope::Genre,
            ActiveNav::Playlist(_) => TableScope::Playlist,
            ActiveNav::Mix(_) => TableScope::Mix,
            _ => return None,
        };
        Some(self.table_view_mut(scope))
    }

    /// Plays the whole table (Play, Shuffle all) from its listing; shuffle (when on) still starts on the first row.
    pub fn play_tracks_view(&mut self, shuffle: bool) {
        if self.pages.tracks.total().unwrap_or(0) == 0 {
            return;
        }
        let first = self.pages.tracks.row(0).map(|tr| tr.id.clone()).filter(|_| self.session.shuffle && !shuffle);
        let (query, source) = (self.tracks_view.to_query(), t(self.session.locale, "tracks.title").to_string());
        self.start_query_queue(query, first, shuffle, source);
    }

    pub fn play_from_tracks_view(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let (query, source) = (self.tracks_view.to_query(), t(self.session.locale, "tracks.title").to_string());
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }

    /// Plays `track_id` within the artist/album page table's current sort and column filters.
    pub fn play_from_page_table(&mut self, scope: TableScope, track_id: &str) {
        if scope == TableScope::Artist {
            return self.play_from_artist_table(track_id);
        }
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = self.table_rows(self.table_view(scope)).iter().map(|&i| self.tracks[i].id.clone()).collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let tr = self.track_by_id(track_id);
        let source = match scope {
            TableScope::Album => tr.map(|t| t.album.clone()),
            _ => tr.map(|t| t.artist.clone()),
        }
        .unwrap_or_default();
        self.start_queue(ids, pos, source, None);
    }

    pub fn play_track_in_album(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let Some(seed) = self.track_by_id(track_id) else { return };
        let (query, source) = (detail_tabs::album_query(seed), seed.album.clone());
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }

    pub fn enqueue_tracks_view(&mut self) {
        let n = self.pages.tracks.total().unwrap_or(0);
        if n == 0 {
            return;
        }
        self.queue_edit(orbis_types::QueueEdit::AppendQuery { query: self.tracks_view.to_query() });
        self.persist();
        self.toast_success(tf(self.session.locale, "tracks.queued_all", &[("n", &n.to_string())]));
    }
}

pub fn render_tracks_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(tid) = app.tracks_view.selected_track.as_deref()
        && let Some(tr) = app.track_by_id(tid)
    {
        return detail::render_track_detail(app, tr, p, cx);
    }
    let st = &app.tracks_view;
    let src = &app.pages.tracks;
    let count = src.total().unwrap_or(0);
    let rows = usize::try_from(count).unwrap_or(usize::MAX);
    let filtered = st.has_active_filters();
    let (top, vh) = st.row_window.get();
    let shown = page_rows::row_range(top, vh, f32::from(p.px(page_rows::TABLE_ROW_H)), rows);
    let (listing, facets) = (Listing::Tracks(st.to_query()), filtered || st.focus_open);
    after_render(cx, move |pages, cx| {
        pages.tracks.set_listing(listing);
        pages.tracks.want(shown.start as u64..shown.end as u64, cx);
        if facets {
            pages.want_facets(cx);
        }
    });
    // The whole library: this listing when nothing filters it, else the facets' count (until they land, this one's).
    let library = if filtered { app.pages.facets().map_or(count, |f| f.total) } else { count };
    let has_popover = st.popover.is_some();

    let backdrop = div().id("tracks-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.tracks_view.close_popovers();
            cx.notify();
        }),
    );

    let body = if src.is_empty() {
        render_empty_state(filtered && app.pages.facets().is_none_or(|f| f.total > 0), p, app, cx)
    } else {
        // Rows not read yet draw a placeholder of the same height.
        let row_at = |n: usize| src.row(n as u64).map(|tr| (tr, None));
        page_rows::render_page_table_rows(TableScope::Library, rows, row_at, app, p, cx).pb(p.px(36.0)).into_any_element()
    };

    div()
        .id("tracks-page")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(render_tracks_header(app, count, library, p, cx))
        .child(render_tracks_toolbar(TableScope::Library, app, p, cx))
        .when(st.focus_open, |el| el.child(render_focus_panel(app, p, cx)))
        .child(render_table_header(TableScope::Library, app, p, cx))
        .child(body)
        .when(has_popover, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}
