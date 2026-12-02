use crate::tracks::TracksViewState;
use orbis_types::library_query::{LibraryQuery, QuerySort};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FavoritesTab {
    #[default]
    All,
    Tracks,
    Albums,
    Mixes,
}

#[derive(Debug, Clone)]
pub struct FavoritesViewState {
    pub tab: FavoritesTab,
    /// Album / mix tabs' text filter; the tracks table filters by column instead.
    pub filter: String,
    pub filter_active: bool,
    pub visible_limit: usize,
    /// The liked-tracks table: same sort, column search and columns as the Tracks page, own state.
    pub table: TracksViewState,
    pub albums_window: crate::tracks::page_rows::RowWindow,
}

impl Default for FavoritesViewState {
    fn default() -> Self {
        Self {
            tab: FavoritesTab::default(),
            filter: String::new(),
            filter_active: false,
            visible_limit: 0,
            table: TracksViewState::liked_table(),
            albums_window: Default::default(),
        }
    }
}

impl FavoritesViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn visible_cap(&self) -> usize {
        if self.visible_limit == 0 { 100 } else { self.visible_limit }
    }
}

/// Every liked track, newest-liked first: what the header adds up and Add-all queues.
pub fn liked_all() -> LibraryQuery {
    LibraryQuery { liked_only: true, liked_order: true, sort: QuerySort::Index, asc: true, ..LibraryQuery::default() }
}

/// The liked tracks of one album (those matching the Albums tab's text filter, when it has one), newest-liked first.
pub fn liked_album(key: &str, filter: &str) -> LibraryQuery {
    LibraryQuery { album_key: Some(key.to_string()), any_q: filter.trim().to_lowercase(), ..liked_all() }
}

pub fn format_total_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_are_the_liked_tracks_newest_first() {
        let all = liked_all();
        assert!(all.liked_only && all.liked_order && all.sort == QuerySort::Index);
        let one = liked_album("a::b", "  Blue ");
        assert_eq!((one.album_key.as_deref(), one.any_q.as_str(), one.liked_only), (Some("a::b"), "blue", true));
        assert_eq!(format_total_duration(3725.0), "1h 02m");
        assert_eq!(format_total_duration(185.0), "3m 05s");
    }
}
