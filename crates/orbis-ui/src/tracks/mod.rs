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
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
pub use filter_sort::{InputRevs, PlayCounts, play_count};
use focus::render_focus_panel;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, deferred, div, prelude::*};
use header::render_tracks_header;
pub use header::render_tracks_toolbar;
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

    pub fn visible_track_ids(&self) -> Vec<String> {
        self.table_rows(&self.tracks_view).iter().map(|&i| self.tracks[i].id.clone()).collect()
    }

    pub fn play_tracks_view(&mut self, shuffle: bool) {
        let ids = self.visible_track_ids();
        if ids.is_empty() {
            return;
        }
        let source = t(self.session.locale, "tracks.title").to_string();
        if shuffle {
            self.start_shuffled_queue(ids, source, None);
        } else {
            self.start_queue(ids, 0, source, None);
        }
    }

    pub fn play_from_tracks_view(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids = self.visible_track_ids();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let source = t(self.session.locale, "tracks.title").to_string();
        self.start_queue(ids, pos, source, None);
    }

    /// Plays `track_id` within the artist/album page table's current sort and column filters.
    pub fn play_from_page_table(&mut self, scope: TableScope, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = self.table_rows(self.table_view(scope)).iter().map(|&i| self.tracks[i].id.clone()).collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let tr = self.track_by_id(track_id);
        let source = match scope {
            TableScope::Genre => self.selected_genre.clone(),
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
        let album_tracks = crate::library_logic::tracks_in_album(&self.tracks, track_id);
        let Some(&lead) = album_tracks.first() else { return };
        let source = lead.album.clone();
        let ids: Vec<String> = album_tracks.into_iter().map(|tr| tr.id.clone()).collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        self.start_queue(ids, pos, source, None);
    }

    pub fn enqueue_tracks_view(&mut self) {
        let ids = self.visible_track_ids();
        if ids.is_empty() {
            return;
        }
        let count = ids.len().to_string();
        self.queue_edit(orbis_types::QueueEdit::Append { ids });
        self.persist();
        self.toast_success(tf(self.session.locale, "tracks.queued_all", &[("n", &count)]));
    }
}

pub fn render_tracks_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(tid) = app.tracks_view.selected_track.as_deref()
        && let Some(tr) = app.track_by_id(tid)
    {
        return detail::render_track_detail(app, tr, p, cx);
    }
    let visible = app.table_rows(&app.tracks_view);
    let visible_len = visible.len();
    let has_popover = app.tracks_view.popover.is_some();

    let backdrop = div().id("tracks-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.tracks_view.close_popovers();
            cx.notify();
        }),
    );

    let body = if visible_len == 0 {
        render_empty_state(!app.tracks.is_empty(), p, app, cx)
    } else {
        let row_at = |n: usize| visible.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None));
        page_rows::render_page_table_rows(TableScope::Library, visible_len, row_at, app, p, cx).pb(p.px(36.0)).into_any_element()
    };

    div()
        .id("tracks-page")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(render_tracks_header(app, visible_len, app.tracks.len(), p, cx))
        .child(render_tracks_toolbar(TableScope::Library, app, p, cx))
        .when(app.tracks_view.focus_open, |el| el.child(render_focus_panel(app, p, cx)))
        .child(render_table_header(TableScope::Library, app, p, cx))
        .child(body)
        .when(has_popover, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}
