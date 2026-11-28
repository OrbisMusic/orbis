mod query;

use orbis_types::Track;
use std::cell::RefCell;
use std::hash::Hash;
use std::sync::Arc;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackColumnVisibility {
    pub index: bool,
    pub length: bool,
    pub artist: bool,
    pub album: bool,
    pub format: bool,
    pub genre: bool,
}

impl Default for TrackColumnVisibility {
    fn default() -> Self {
        Self {
            index: true,
            length: true,
            artist: true,
            album: true,
            format: true,
            genre: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct TracksCache {
    list_key: u64,
    indices: Arc<Vec<usize>>,
    facet_key: u64,
    formats: Vec<(String, usize)>,
    genres: Vec<(String, usize)>,
}

#[derive(Debug, Clone)]
pub struct TracksViewState {
    pub sort_col: TrackSortColumn,
    pub sort_asc: bool,
    pub focus_open: bool,
    pub favorites_only: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub title_query: String,
    pub artist_query: String,
    pub album_query: String,
    pub active_search: Option<TrackFilterColumn>,
    pub popover: Option<TracksPopover>,
    pub columns: TrackColumnVisibility,
    cache: RefCell<TracksCache>,
}

impl Default for TracksViewState {
    fn default() -> Self {
        Self {
            sort_col: TrackSortColumn::Artist,
            sort_asc: true,
            focus_open: false,
            favorites_only: false,
            focus_format: None,
            focus_genre: None,
            title_query: String::new(),
            artist_query: String::new(),
            album_query: String::new(),
            active_search: None,
            popover: None,
            columns: TrackColumnVisibility::default(),
            cache: RefCell::new(TracksCache::default()),
        }
    }
}

impl TracksViewState {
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
    pub fn toggle_popover(&mut self, kind: TracksPopover) {
        self.popover = if self.popover == Some(kind) {
            None
        } else {
            Some(kind)
        };
    }
    pub fn invalidate_cache(&self) {
        *self.cache.borrow_mut() = TracksCache::default();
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
            || !self.title_query.trim().is_empty()
            || !self.artist_query.trim().is_empty()
            || !self.album_query.trim().is_empty()
    }

    pub fn clear_filters(&mut self) {
        self.favorites_only = false;
        self.focus_format = None;
        self.focus_genre = None;
        self.title_query.clear();
        self.artist_query.clear();
        self.album_query.clear();
        self.active_search = None;
    }
}

pub fn format_spec_label(t: &Track) -> (String, String) {
    if t.is_dsd {
        return (
            t.format.to_uppercase(),
            format!("{:.1} MHz", f64::from(t.sample_rate) / 1_000_000.0),
        );
    }
    let khz = f64::from(t.sample_rate) / 1000.0;
    let khz_str = if khz.fract().abs() < 0.05 {
        format!("{khz:.0}k")
    } else {
        format!("{khz:.1}k")
    };
    let detail = if t.is_lossy {
        khz_str
    } else {
        format!("{}/{khz_str}", t.bit_depth)
    };
    (t.format.to_uppercase(), detail)
}

#[cfg(test)]
#[path = "../state_tests.rs"]
mod tests;
