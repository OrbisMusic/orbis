use crate::genre_catalog::resolve_track_genre;
use orbis_types::Track;
use orbis_types::artist_view::ArtistQuery;
use std::collections::{HashMap, HashSet};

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

#[derive(Debug, Clone, Default)]
pub struct ArtistsViewState {
    pub sort: ArtistSort,
    pub fav_only: bool,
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

impl ArtistsViewState {
    /// The artists the grid lists, as the catalog is asked for them.
    pub fn query(&self) -> ArtistQuery {
        ArtistQuery { fav_only: self.fav_only, filter: self.filter.clone(), sort: self.sort }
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

struct ArtistAcc {
    key: String,
    name: String,
    albums: HashSet<String>,
    genres: Vec<String>,
    genres_seen: HashSet<String>,
    best_quality: (bool, u32, u8),
    tracks: Vec<usize>,
}

/// One artist of the in-memory library, with track positions: what `OrbisApp::artist_groups_cache` is typed with until
/// `app.tracks` goes.
pub struct ArtistIndexGroup {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub best_quality: (bool, u32, u8),
    pub lead: usize,
    pub tracks: Vec<usize>,
    pub genres: Vec<String>,
}

pub fn artist_index_groups(tracks: &[Track]) -> Vec<ArtistIndexGroup> {
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut raw: Vec<ArtistAcc> = Vec::new();
    for (ti, tr) in tracks.iter().enumerate() {
        let display = tr.artist.trim();
        let name = if display.is_empty() { "Unknown Artist".to_string() } else { display.to_string() };
        let key = artist_key(&name);
        let alb = tr.cluster_key();
        let genre = resolve_track_genre(tr);
        let g_key = genre.to_lowercase();
        let quality = (!tr.is_lossy, tr.sample_rate, tr.bit_depth);
        if let Some(&idx) = idx_by_key.get(&key) {
            let entry = &mut raw[idx];
            entry.albums.insert(alb);
            if entry.genres_seen.insert(g_key) {
                entry.genres.push(genre);
            }
            if quality > entry.best_quality {
                entry.best_quality = quality;
            }
            entry.tracks.push(ti);
        } else {
            idx_by_key.insert(key.clone(), raw.len());
            let mut albums = HashSet::new();
            albums.insert(alb);
            let mut genres_seen = HashSet::new();
            genres_seen.insert(g_key);
            raw.push(ArtistAcc { key, name, albums, genres: vec![genre], genres_seen, best_quality: quality, tracks: vec![ti] });
        }
    }

    raw.into_iter()
        .map(|acc| {
            let lead = acc.tracks.iter().copied().find(|&i| tracks[i].cover_path.is_some()).unwrap_or(acc.tracks[0]);
            let monogram = artist_monogram(&acc.name);
            ArtistIndexGroup {
                key: acc.key,
                name: acc.name,
                monogram,
                album_count: acc.albums.len(),
                best_quality: acc.best_quality,
                lead,
                tracks: acc.tracks,
                genres: acc.genres,
            }
        })
        .collect()
}
