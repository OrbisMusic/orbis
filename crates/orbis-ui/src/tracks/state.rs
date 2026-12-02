use crate::state::ActiveNav;
use orbis_types::{AlbumGraphDetails, Track};
use std::cell::RefCell;
use std::sync::Arc;

mod filters;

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
    FormatSelect,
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
pub(crate) struct TracksCache {
    /// Playlist tables' rows (`playlist_slots`).
    pub(super) list_key: u64,
    pub(super) indices: Arc<Vec<usize>>,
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
    pub format_search: String,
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
    pub(crate) cache: RefCell<TracksCache>,
}

impl TracksViewState {
    /// Artist pages hide the redundant Artist column by default.
    pub fn artist_page() -> Self {
        Self { columns: TrackColumnVisibility { artist: false, ..Default::default() }, ..Default::default() }
    }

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
            format_search: String::new(),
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
