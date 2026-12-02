use crate::genre_catalog::resolve_track_genre;
use crate::state::ActiveNav;
use orbis_types::{AlbumGraphDetails, Track};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// `(label, count)` buckets for a focus facet.
pub type FacetCounts = Vec<(String, usize)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TrackSortColumn {
    Index,
    Title,
    Duration,
    #[default]
    Artist,
    Album,
    Format,
    Genre,
    Rating,
    Plays,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFilterColumn {
    Title,
    Artist,
    Album,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TracksPopover {
    PlayMenu,
    Columns,
}

/// Which tracks table the shared header, rows and popovers drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableScope {
    Library,
    Favorites,
    Artist,
    Album,
    Genre,
    Playlist,
    Mix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackDetailTab {
    #[default]
    Tracks,
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackColumnVisibility {
    pub index: bool,
    pub length: bool,
    pub artist: bool,
    pub album: bool,
    pub format: bool,
    pub genre: bool,
    pub rating: bool,
    pub plays: bool,
}

impl Default for TrackColumnVisibility {
    fn default() -> Self {
        Self { index: true, length: true, artist: true, album: true, format: true, genre: false, rating: true, plays: true }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct TracksCache {
    /// The table's rows (see `visible_indices_at`).
    pub(super) rows: crate::bg_cache::BgCache<Vec<usize>>,
    /// Playlist tables' rows (`playlist_slots`).
    pub(super) list_key: u64,
    pub(super) indices: Arc<Vec<usize>>,
    pub(super) facet_key: u64,
    pub(super) formats: Vec<(String, usize)>,
    pub(super) genres: Vec<(String, usize)>,
    pub(super) sib_key: (u64, String),
    pub(super) siblings: Arc<Vec<usize>>,
    pub(super) graph_id: String,
    pub(super) graph: Option<Arc<AlbumGraphDetails>>,
}

#[derive(Debug, Clone)]
pub struct TracksViewState {
    pub sort_col: TrackSortColumn,
    pub sort_asc: bool,
    pub focus_open: bool,
    pub favorites_only: bool,
    /// The Favorites page table: only liked tracks (not a clearable filter), and `#` sorts newest-liked first.
    pub liked_table: bool,
    /// The artist page table: only this artist's tracks (`artists::artist_key`), not a clearable filter.
    pub only_artist: Option<String>,
    /// The album page table: only this album's tracks (`Track::cluster_key`).
    pub only_album: Option<String>,
    /// Mirror `group_genres`: once local tracks exist, ignore the rest (so counts match the genre hero).
    pub local_only: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    /// Hide tracks rated below this (0 = any).
    pub min_rating: u8,
    pub title_query: String,
    pub artist_query: String,
    pub album_query: String,
    pub active_search: Option<TrackFilterColumn>,
    pub popover: Option<TracksPopover>,
    pub columns: TrackColumnVisibility,
    pub selected_track: Option<String>,
    pub detail_tab: TrackDetailTab,
    pub detail_return_nav: Option<ActiveNav>,
    /// Row whose title column the pointer is on (the 1s reveal timer checks it is still there).
    pub title_hover: Option<String>,
    /// Row showing the quick-action bar; it stays until the pointer leaves that row.
    pub actions_row: Option<String>,
    /// Measured (title + heart column, row, action bar) widths, to place the bar right after the title
    /// column yet never past the row's options column.
    pub title_col_w: std::rc::Rc<std::cell::Cell<f32>>,
    pub row_w: std::rc::Rc<std::cell::Cell<f32>>,
    pub bar_w: std::rc::Rc<std::cell::Cell<f32>>,
    /// Page tables only: where the rows sat last paint, to build just the visible ones.
    pub row_window: super::page_rows::RowWindow,
    pub(super) cache: RefCell<TracksCache>,
}

impl TracksViewState {
    /// Album pages read in disc order (library order) with no redundant Album column.
    pub fn album_page() -> Self {
        Self { sort_col: TrackSortColumn::Index, columns: TrackColumnVisibility { album: false, ..Default::default() }, ..Default::default() }
    }

    /// Playlist pages: `#` is the playlist's own (drag-reorderable) order.
    pub fn playlist_page() -> Self {
        Self { sort_col: TrackSortColumn::Index, ..Default::default() }
    }

    /// Rows are in the playlist's own order with nothing hidden, so dragging a row maps to a real move.
    pub fn custom_order(&self) -> bool {
        self.sort_col == TrackSortColumn::Index
            && self.sort_asc
            && self.title_query.trim().is_empty()
            && self.artist_query.trim().is_empty()
            && self.album_query.trim().is_empty()
    }

    pub fn genre_page() -> Self {
        Self { local_only: true, ..Default::default() }
    }
}

impl Default for TracksViewState {
    fn default() -> Self {
        Self {
            sort_col: TrackSortColumn::Artist,
            sort_asc: true,
            focus_open: false,
            favorites_only: false,
            liked_table: false,
            only_artist: None,
            only_album: None,
            local_only: false,
            focus_format: None,
            focus_genre: None,
            min_rating: 0,
            title_query: String::new(),
            artist_query: String::new(),
            album_query: String::new(),
            active_search: None,
            popover: None,
            columns: TrackColumnVisibility::default(),
            selected_track: None,
            detail_tab: TrackDetailTab::Tracks,
            detail_return_nav: None,
            title_hover: None,
            actions_row: None,
            title_col_w: Default::default(),
            row_w: Default::default(),
            bar_w: Default::default(),
            row_window: Default::default(),
            cache: RefCell::new(TracksCache::default()),
        }
    }
}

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

    pub fn focus_facets(&self, tracks: &[Track], rev: u64) -> (FacetCounts, FacetCounts) {
        let key = Self::tracks_fingerprint(tracks, rev).max(1);
        let mut cache = self.cache.borrow_mut();
        if cache.facet_key == key {
            return (cache.formats.clone(), cache.genres.clone());
        }
        let mut format_counts = BTreeMap::<String, usize>::new();
        let mut genre_counts = BTreeMap::<String, usize>::new();
        for tr in tracks {
            *format_counts.entry(tr.format.to_uppercase()).or_insert(0) += 1;
            *genre_counts.entry(resolve_track_genre(tr)).or_insert(0) += 1;
        }
        let mut genres: Vec<(String, usize)> = genre_counts.into_iter().collect();
        genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        genres.truncate(10);
        cache.formats = format_counts.into_iter().collect();
        cache.genres = genres;
        cache.facet_key = key;
        (cache.formats.clone(), cache.genres.clone())
    }
}

pub fn format_spec_label(t: &Track) -> (String, String) {
    if t.is_dsd {
        return (t.format.to_uppercase(), format!("{:.1} MHz", f64::from(t.sample_rate) / 1_000_000.0));
    }
    let khz = f64::from(t.sample_rate) / 1000.0;
    let khz_str = if khz.fract().abs() < 0.05 { format!("{khz:.0}k") } else { format!("{khz:.1}k") };
    let detail = if t.is_lossy { khz_str } else { format!("{}/{khz_str}", t.bit_depth) };
    (t.format.to_uppercase(), detail)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
