use orbis_types::artist_view::ArtistQuery;

pub use orbis_types::artist_view::ArtistSort;

/// The sort the button cycles to after `sort`.
pub fn next_sort(sort: ArtistSort) -> ArtistSort {
    match sort {
        ArtistSort::ByName => ArtistSort::ByAlbums,
        ArtistSort::ByAlbums => ArtistSort::ByTracks,
        ArtistSort::ByTracks => ArtistSort::ByFormat,
        ArtistSort::ByFormat => ArtistSort::ByRating,
        ArtistSort::ByRating => ArtistSort::ByName,
    }
}

pub fn sort_label_key(sort: ArtistSort) -> &'static str {
    match sort {
        ArtistSort::ByName => "artists.sort_name",
        ArtistSort::ByAlbums => "artists.sort_albums",
        ArtistSort::ByTracks => "artists.sort_tracks",
        ArtistSort::ByFormat => "artists.sort_format",
        ArtistSort::ByRating => "artists.sort_rating",
    }
}

#[derive(Debug, Clone)]
pub struct ArtistsViewState {
    pub sort: ArtistSort,
    pub fav_only: bool,
    pub focus_open: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub min_rating: u8,
    pub filter: String,
    pub filter_active: bool,
    pub selected_artist: Option<String>,
    /// Artist page shows the About tab instead of tracks + discography.
    pub about_tab: bool,
    /// The artist page's tracks table (same as the Tracks page); `only_artist` follows `selected_artist`.
    pub table: crate::tracks::TracksViewState,
    pub grid_window: crate::tracks::page_rows::RowWindow,
    pub albums_window: crate::tracks::page_rows::RowWindow,
}

impl Default for ArtistsViewState {
    fn default() -> Self {
        Self {
            sort: ArtistSort::default(),
            fav_only: false,
            focus_open: false,
            focus_format: None,
            focus_genre: None,
            min_rating: 0,
            filter: String::new(),
            filter_active: false,
            selected_artist: None,
            about_tab: false,
            table: crate::tracks::TracksViewState::artist_page(),
            grid_window: Default::default(),
            albums_window: Default::default(),
        }
    }
}

impl ArtistsViewState {
    /// The artists the grid lists, as the catalog is asked for them.
    pub fn query(&self) -> ArtistQuery {
        ArtistQuery {
            fav_only: self.fav_only,
            filter: self.filter.clone(),
            sort: self.sort,
            focus_format: self.focus_format.clone(),
            focus_genre: self.focus_genre.clone(),
            min_rating: self.min_rating,
        }
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }
}

pub use orbis_types::catalog_keys::artist_key;

/// Computes a Roon-style 2-character editorial monogram (e.g. "Elephant Parade" -> "EP",
/// "Bond Quartet Official" -> "BO", "Elektronomia" -> "EA", "hoangbao1707" -> "H7").
pub fn artist_monogram(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let up = |c: char| c.to_uppercase().to_string();
    match words.as_slice() {
        [] => "?".into(),
        [single] => {
            let mut chars = single.chars();
            match (chars.next(), chars.next_back()) {
                (Some(a), Some(b)) => format!("{}{}", up(a), up(b)),
                (Some(a), None) => up(a),
                _ => "?".into(),
            }
        }
        [first, .., last] => {
            let a = first.chars().next().map(up).unwrap_or_default();
            let b = last.chars().next().map(up).unwrap_or_default();
            format!("{a}{b}")
        }
    }
}
