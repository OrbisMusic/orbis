use crate::genre_catalog::{GENRE_ENCYCLOPEDIA, resolve_track_genre};
use orbis_types::Track;
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// Locale key for the name given to a playlist created with an empty name field.
pub const DEFAULT_NEW_PLAYLIST_NAME: &str = "playlist.default_name";

/// Lowercase letters and digits only, so "Blue in Green" == "blue in green" and "02 Freddie" == "02_freddie".
pub fn norm_key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn is_hires_track(t: &Track) -> bool {
    t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000
}

pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.chars().flat_map(char::to_lowercase).cmp(b.chars().flat_map(char::to_lowercase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GenreSort {
    #[default]
    ByAlbums,
    Alphabetical,
}

impl GenreSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByAlbums => Self::Alphabetical,
            Self::Alphabetical => Self::ByAlbums,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByAlbums => "genres.sort_albums",
            Self::Alphabetical => "genres.sort_alpha",
        }
    }
}

pub struct GenreGroup<'a> {
    pub name: String,
    pub album_count: usize,
    pub lead: Option<&'a Track>,
    pub tracks: Vec<&'a Track>,
}

/// Groups real library tracks by resolved music genre, optionally including all 27 canonical genres.
pub fn group_genres(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreGroup<'_>> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, HashSet<String>, Vec<&Track>)> = Vec::new();
    for track in tracks {
        if has_local && !track.id.starts_with("local-") {
            continue;
        }
        let display = resolve_track_genre(track);
        let key = display.to_lowercase();
        // Placeholder albums ("Local Library") are not albums, matching `group_albums`.
        let alb = track.has_album().then(|| track.cluster_key());
        if let Some(&idx) = idx_by_key.get(&key) {
            groups[idx].1.extend(alb);
            groups[idx].2.push(track);
        } else {
            idx_by_key.insert(key, groups.len());
            groups.push((display, alb.into_iter().collect(), vec![track]));
        }
    }
    let mut out: Vec<GenreGroup<'_>> = groups
        .into_iter()
        .map(|(name, albs, list)| {
            let lead = list.iter().copied().find(|t| t.cover_path.is_some()).or_else(|| list.first().copied());
            GenreGroup { name, album_count: albs.len(), lead, tracks: list }
        })
        .collect();
    if include_all {
        for meta in GENRE_ENCYCLOPEDIA {
            if !idx_by_key.contains_key(&meta.name.to_lowercase()) {
                out.push(GenreGroup { name: meta.name.into(), album_count: 0, lead: None, tracks: Vec::new() });
            }
        }
    }
    match sort {
        GenreSort::ByAlbums => out.sort_by(|a, b| {
            b.album_count
                .cmp(&a.album_count)
                .then_with(|| b.tracks.len().cmp(&a.tracks.len()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        GenreSort::Alphabetical => {
            out.sort_by_key(|a| a.name.to_lowercase());
        }
    }
    out
}

pub struct AlbumGroup<'a> {
    pub key: String,
    pub lead: &'a Track,
    pub tracks: Vec<&'a Track>,
}

/// An album edition as (cluster key, track indices).
pub type AlbumIndexGroup = (String, Vec<usize>);

/// Groups tracks into unique album editions as indices into `tracks`, first-seen order; untagged singles are left out.
pub fn album_index_groups<T: Borrow<Track>>(tracks: &[T]) -> Vec<AlbumIndexGroup> {
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<AlbumIndexGroup> = Vec::new();
    for (i, track) in tracks.iter().enumerate().filter(|(_, t)| (*t).borrow().has_album()) {
        let key = track.borrow().cluster_key();
        if let Some(&idx) = index_by_key.get(&key) {
            groups[idx].1.push(i);
        } else {
            index_by_key.insert(key.clone(), groups.len());
            groups.push((key, vec![i]));
        }
    }
    groups
}

impl<'a> AlbumGroup<'a> {
    pub fn from_indices<T: Borrow<Track>>(key: String, indices: &[usize], tracks: &'a [T]) -> Self {
        let refs: Vec<&'a Track> = indices.iter().map(|&i| tracks[i].borrow()).collect();
        AlbumGroup { key, lead: refs[0], tracks: refs }
    }
}

/// Groups tracks (owned or borrowed) into unique album editions preserving first-seen order.
pub fn group_albums<T: Borrow<Track>>(tracks: &[T]) -> Vec<AlbumGroup<'_>> {
    album_index_groups(tracks).into_iter().map(|(key, ix)| AlbumGroup::from_indices(key, &ix, tracks)).collect()
}

/// Returns all tracks sharing the album cluster of `seed_track_id`.
pub fn tracks_in_album<'a>(tracks: &'a [Track], seed_track_id: &str) -> Vec<&'a Track> {
    let Some(seed) = tracks.iter().find(|t| t.id == seed_track_id) else {
        return Vec::new();
    };
    let target_key = seed.cluster_key();
    tracks.iter().filter(|t| t.cluster_key() == target_key).collect()
}

/// Shared search predicate for both preview rows and Enter submission.
pub fn track_matches_query(t: &Track, query_lower: &str) -> bool {
    t.title.to_lowercase().contains(query_lower)
        || t.artist.to_lowercase().contains(query_lower)
        || t.album.to_lowercase().contains(query_lower)
        || t.genre.to_lowercase().contains(query_lower)
}

pub fn fresh_shuffle_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ 0xA076_1D64_78BD_642F
}

/// In-place Fisher–Yates shuffle using SplitMix64 (no external RNG crate needed).
pub fn fisher_yates_shuffle(items: &mut [String], mut state: u64) {
    if items.len() < 2 {
        return;
    }
    let mut next_u64 = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..items.len()).rev() {
        let j = (next_u64() as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Places `base[anchor]` first and shuffles the remaining items.
pub fn build_shuffled_queue(base: &[String], anchor: usize, seed: u64) -> Vec<String> {
    if base.is_empty() {
        return Vec::new();
    }
    let idx = anchor.min(base.len() - 1);
    let chosen = base[idx].clone();
    let mut rest: Vec<String> = base
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != idx)
        .map(|(_, id)| id.clone())
        .collect();
    fisher_yates_shuffle(&mut rest, seed);
    let mut out = Vec::with_capacity(base.len());
    out.push(chosen);
    out.extend(rest);
    out
}

#[cfg(test)]
#[path = "library_logic_tests.rs"]
mod tests;
