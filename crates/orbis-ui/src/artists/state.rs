use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::cmp_ci;
use crate::rating::{self, Ratings, rating_in, sort_by_rating};
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArtistSort {
    #[default]
    ByName,
    ByAlbums,
    ByTracks,
    ByFormat,
    ByRating,
}

impl ArtistSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByName => Self::ByAlbums,
            Self::ByAlbums => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByRating,
            Self::ByRating => Self::ByName,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByName => "artists.sort_name",
            Self::ByAlbums => "artists.sort_albums",
            Self::ByTracks => "artists.sort_tracks",
            Self::ByFormat => "artists.sort_format",
            Self::ByRating => "artists.sort_rating",
        }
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
    /// Filtered, sorted artist positions for the grid; keyed on the catalog and the controls above.
    pub order_cache: crate::library_logic::KeyedCache<Vec<usize>>,
    /// Every artist in the current sort, so a filter keystroke only filters.
    pub sorted_cache: crate::library_logic::KeyedCache<Vec<usize>>,
    pub albums_window: crate::tracks::page_rows::RowWindow,
}

impl ArtistsViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }
}

pub struct ArtistGroup<'a> {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub best_quality: (bool, u32, u8),
    pub lead: &'a Track,
    pub tracks: Vec<&'a Track>,
    pub genres: Vec<String>,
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
    /// Lowercased album names, for the filter's search text.
    album_names: HashSet<String>,
    genres: Vec<String>,
    genres_seen: HashSet<String>,
    best_quality: (bool, u32, u8),
    tracks: Vec<usize>,
}

/// An [`ArtistGroup`] with track positions instead of borrows, so it can be cached across frames.
pub struct ArtistIndexGroup {
    pub key: String,
    pub name: String,
    pub monogram: String,
    pub album_count: usize,
    pub best_quality: (bool, u32, u8),
    pub lead: usize,
    pub tracks: Vec<usize>,
    pub genres: Vec<String>,
    /// Key, genres and album names, lowercased: what the filter matches.
    search_text: String,
}

impl ArtistIndexGroup {
    pub fn resolve<'a>(&self, tracks: &'a [Track]) -> ArtistGroup<'a> {
        ArtistGroup {
            key: self.key.clone(),
            name: self.name.clone(),
            monogram: self.monogram.clone(),
            album_count: self.album_count,
            best_quality: self.best_quality,
            lead: &tracks[self.lead],
            tracks: self.tracks.iter().map(|&i| &tracks[i]).collect(),
            genres: self.genres.clone(),
        }
    }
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
            entry.album_names.insert(tr.album.to_lowercase());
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
            let album_names = HashSet::from([tr.album.to_lowercase()]);
            raw.push(ArtistAcc { key, name, albums, album_names, genres: vec![genre], genres_seen, best_quality: quality, tracks: vec![ti] });
        }
    }

    raw.into_iter()
        .map(|acc| {
            let lead = acc.tracks.iter().copied().find(|&i| tracks[i].cover_path.is_some()).unwrap_or(acc.tracks[0]);
            let monogram = artist_monogram(&acc.name);
            // One haystack per artist so a filter keystroke is one `contains` per artist, not one per track.
            // Lines are joined by '\n', which a typed query cannot contain, so no match spans two of them.
            let mut search_text = acc.key.clone();
            for part in acc.genres.iter().map(|g| g.to_lowercase()).chain(acc.album_names) {
                search_text.push('\n');
                search_text.push_str(&part);
            }
            ArtistIndexGroup {
                search_text,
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

/// Track ids of the artists in `order`, in that order (Play / Shuffle on the Artists page).
pub fn visible_artist_track_ids(groups: &[ArtistIndexGroup], order: &[usize], tracks: &[Track]) -> Vec<String> {
    order.iter().flat_map(|&g| groups[g].tracks.iter().map(|&i| tracks[i].id.clone())).collect()
}

/// Positions in `groups` of the artists the filters keep, in display order.
pub fn filter_and_sort_artists(
    groups: &[ArtistIndexGroup],
    tracks: &[Track],
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: ArtistSort,
    ratings: &Ratings,
) -> Vec<usize> {
    filter_sorted_artists(groups, &sort_artists(groups, sort, ratings), tracks, liked, fav_only, query)
}

/// Every artist in display order. Cached per sort by the page, so typing a filter never re-sorts.
pub fn sort_artists(groups: &[ArtistIndexGroup], sort: ArtistSort, ratings: &Ratings) -> Vec<usize> {
    let mut order: Vec<usize> = (0..groups.len()).collect();
    let g = |i: &usize| &groups[*i];
    match sort {
        ArtistSort::ByName => order.sort_by(|a, b| cmp_ci(&g(a).name, &g(b).name)),
        ArtistSort::ByRating => {
            order.sort_by(|a, b| cmp_ci(&g(a).name, &g(b).name));
            sort_by_rating(&mut order, |i| rating_in(ratings, &rating::artist_key(&g(i).key)));
        }
        ArtistSort::ByAlbums => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.album_count.cmp(&a.album_count).then_with(|| b.tracks.len().cmp(&a.tracks.len())).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByTracks => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.tracks.len().cmp(&a.tracks.len()).then_with(|| b.album_count.cmp(&a.album_count)).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByFormat => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.best_quality.cmp(&a.best_quality).then_with(|| cmp_ci(&a.name, &b.name))
        }),
    }
    order
}

/// The artists of `sorted` the filters keep, still in its order.
pub fn filter_sorted_artists(groups: &[ArtistIndexGroup], sorted: &[usize], tracks: &[Track], liked: &[String], fav_only: bool, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only { liked.iter().map(String::as_str).collect() } else { HashSet::new() };
    sorted
        .iter()
        .copied()
        .filter(|&g| !fav_only || groups[g].tracks.iter().any(|&i| liked_set.contains(tracks[i].id.as_str())))
        .filter(|&g| q.is_empty() || groups[g].search_text.contains(&q))
        .collect()
}
