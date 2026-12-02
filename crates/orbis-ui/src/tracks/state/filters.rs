//! A table's filters and sort: what the catalog answers in SQL (`to_query`) and how the controls change them.

use super::{TrackFilterColumn, TrackSortColumn, TracksPopover, TracksViewState};
use orbis_types::Track;
use std::hash::{DefaultHasher, Hash, Hasher};

impl TracksViewState {
    /// The same question `visible_indices` answers, for the catalog to answer in SQL.
    pub fn to_query(&self) -> orbis_types::library_query::LibraryQuery {
        use orbis_types::library_query::{LibraryQuery, QuerySort};
        let sort = match self.sort_col {
            TrackSortColumn::Index => QuerySort::Index,
            TrackSortColumn::Title => QuerySort::Title,
            TrackSortColumn::Duration => QuerySort::Duration,
            TrackSortColumn::Artist => QuerySort::Artist,
            TrackSortColumn::Album => QuerySort::Album,
            TrackSortColumn::Format => QuerySort::Format,
            TrackSortColumn::Genre => QuerySort::Genre,
            TrackSortColumn::Rating => QuerySort::Rating,
            TrackSortColumn::Plays => QuerySort::Plays,
        };
        let norm = |s: &str| s.trim().to_lowercase();
        LibraryQuery {
            liked_only: self.favorites_only || self.liked_table,
            liked_order: self.liked_table,
            artist_key: self.only_artist.clone(),
            album_key: self.only_album.clone(),
            local_only: self.local_only,
            focus_format: self.focus_format.clone(),
            focus_genre: self.focus_genre.clone(),
            min_rating: self.min_rating,
            title_q: norm(&self.title_query),
            artist_q: norm(&self.artist_query),
            album_q: norm(&self.album_query),
            any_q: String::new(),
            playlist: None,
            sort,
            asc: self.sort_asc,
        }
    }

    pub fn liked_table() -> Self {
        Self { sort_col: TrackSortColumn::Index, liked_table: true, ..Self::default() }
    }

    pub fn toggle_sort(&mut self, col: TrackSortColumn) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = true;
        }
    }

    pub fn close_popovers(&mut self) {
        self.popover = None;
    }
    /// Page tables (artist / album / genre) are shared across pages: drop what was typed or opened for the last one.
    /// A playlist or mix opened anew: its own order, no column filters.
    pub fn reset_to_own_order(&mut self) {
        self.reset_page_transient();
        self.sort_col = TrackSortColumn::Index;
        self.sort_asc = true;
    }

    pub fn reset_page_transient(&mut self) {
        self.popover = None;
        self.active_search = None;
        self.title_query.clear();
        self.artist_query.clear();
        self.album_query.clear();
    }
    pub fn toggle_popover(&mut self, kind: TracksPopover) {
        self.popover = if self.popover == Some(kind) { None } else { Some(kind) };
    }

    pub fn query_for(&self, col: TrackFilterColumn) -> &str {
        match col {
            TrackFilterColumn::Title => &self.title_query,
            TrackFilterColumn::Artist => &self.artist_query,
            TrackFilterColumn::Album => &self.album_query,
        }
    }

    pub fn query_mut(&mut self, col: TrackFilterColumn) -> &mut String {
        match col {
            TrackFilterColumn::Title => &mut self.title_query,
            TrackFilterColumn::Artist => &mut self.artist_query,
            TrackFilterColumn::Album => &mut self.album_query,
        }
    }

    pub fn has_active_filters(&self) -> bool {
        self.favorites_only
            || self.focus_format.is_some()
            || self.focus_genre.is_some()
            || self.min_rating > 0
            || !self.title_query.trim().is_empty()
            || !self.artist_query.trim().is_empty()
            || !self.album_query.trim().is_empty()
    }

    pub fn clear_filters(&mut self) {
        self.favorites_only = false;
        self.focus_format = None;
        self.focus_genre = None;
        self.min_rating = 0;
        self.title_query.clear();
        self.artist_query.clear();
        self.album_query.clear();
        self.active_search = None;
    }

    /// `rev` is `OrbisApp::tracks_rev`, bumped on every catalog edit (len + ends alone miss in-place retags).
    pub(crate) fn tracks_fingerprint(tracks: &[Track], rev: u64) -> u64 {
        let mut h = DefaultHasher::new();
        rev.hash(&mut h);
        tracks.len().hash(&mut h);
        if let Some(first) = tracks.first() {
            first.id.hash(&mut h);
        }
        if let Some(last) = tracks.last() {
            last.id.hash(&mut h);
        }
        h.finish()
    }
}
