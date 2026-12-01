use crate::genre_catalog::{GENRE_ENCYCLOPEDIA, resolve_track_genre};
use orbis_types::Track;
use std::borrow::Borrow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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

/// A [`GenreGroup`] with track positions instead of borrows, so it can be cached across frames.
pub struct GenreIndexGroup {
    pub name: String,
    pub album_count: usize,
    pub lead: Option<usize>,
    pub tracks: Vec<usize>,
}

impl GenreIndexGroup {
    pub fn resolve<'a>(&self, tracks: &'a [Track]) -> GenreGroup<'a> {
        GenreGroup {
            name: self.name.clone(),
            album_count: self.album_count,
            lead: self.lead.map(|i| &tracks[i]),
            tracks: self.tracks.iter().map(|&i| &tracks[i]).collect(),
        }
    }
}

/// Groups real library tracks by resolved music genre, optionally including all 27 canonical genres.
pub fn group_genres(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreGroup<'_>> {
    genre_index_groups(tracks, sort, include_all).iter().map(|g| g.resolve(tracks)).collect()
}

pub fn genre_index_groups(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreIndexGroup> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, HashSet<String>, Vec<usize>)> = Vec::new();
    for (ti, track) in tracks.iter().enumerate() {
        if has_local && !track.id.starts_with("local-") {
            continue;
        }
        let display = resolve_track_genre(track);
        let key = display.to_lowercase();
        // Placeholder albums ("Local Library") are not albums, matching `group_albums`.
        let alb = track.has_album().then(|| track.cluster_key());
        if let Some(&idx) = idx_by_key.get(&key) {
            groups[idx].1.extend(alb);
            groups[idx].2.push(ti);
        } else {
            idx_by_key.insert(key, groups.len());
            groups.push((display, alb.into_iter().collect(), vec![ti]));
        }
    }
    let mut out: Vec<GenreIndexGroup> = groups
        .into_iter()
        .map(|(name, albs, list)| {
            let lead = list.iter().copied().find(|&i| tracks[i].cover_path.is_some()).or_else(|| list.first().copied());
            GenreIndexGroup { name, album_count: albs.len(), lead, tracks: list }
        })
        .collect();
    if include_all {
        for meta in GENRE_ENCYCLOPEDIA {
            if !idx_by_key.contains_key(&meta.name.to_lowercase()) {
                out.push(GenreIndexGroup { name: meta.name.into(), album_count: 0, lead: None, tracks: Vec::new() });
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

/// One catalog-derived value, rebuilt only when its key changes: pages rebuild on every frame, hover and clock tick.
pub struct KeyedCache<T>(RefCell<Option<(u64, Rc<T>)>>);

impl<T> Default for KeyedCache<T> {
    fn default() -> Self { Self(RefCell::new(None)) }
}

impl<T> KeyedCache<T> {
    pub fn get(&self, key: impl Hash, build: impl FnOnce() -> T) -> Rc<T> {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        let key = h.finish();
        if let Some((k, v)) = &*self.0.borrow()
            && *k == key
        {
            return Rc::clone(v);
        }
        let v = Rc::new(build());
        *self.0.borrow_mut() = Some((key, Rc::clone(&v)));
        v
    }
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
    contains_ci(&t.title, query_lower)
        || contains_ci(&t.artist, query_lower)
        || contains_ci(&t.album, query_lower)
        || contains_ci(&t.genre, query_lower)
}

/// `hay.to_lowercase().contains(needle_lower)` without allocating: filters run over every track per keystroke.
pub fn contains_ci(hay: &str, needle_lower: &str) -> bool {
    if hay.is_ascii() && needle_lower.is_ascii() {
        let n = needle_lower.as_bytes();
        return n.is_empty() || hay.as_bytes().windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }
    needle_lower.is_empty()
        || hay.char_indices().any(|(i, _)| {
            let mut h = hay[i..].chars().flat_map(char::to_lowercase);
            needle_lower.chars().all(|c| h.next() == Some(c))
        })
}

pub fn fresh_shuffle_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ 0xA076_1D64_78BD_642F
}

/// In-place Fisher–Yates shuffle using SplitMix64 (no external RNG crate needed).
pub fn fisher_yates_shuffle<T>(items: &mut [T], mut state: u64) {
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
