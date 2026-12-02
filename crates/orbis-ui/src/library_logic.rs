mod genres;

pub use genres::GenreSort;
#[cfg(test)]
pub use genres::{GenreIndexGroup, genre_index_groups, group_genres};
use orbis_types::Track;
use std::borrow::Borrow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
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

/// One catalog-derived value, rebuilt only when its key changes: pages rebuild on every frame, hover and clock tick.
pub struct KeyedCache<T>(RefCell<Option<(u64, Rc<T>)>>);

impl<T> Default for KeyedCache<T> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

/// Clones share the cached value; a clone rebuilds on its own once its key moves on.
impl<T> Clone for KeyedCache<T> {
    fn clone(&self) -> Self {
        Self(RefCell::new(self.0.borrow().clone()))
    }
}

impl<T> std::fmt::Debug for KeyedCache<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyedCache")
    }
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
    contains_ci(&t.title, query_lower) || contains_ci(&t.artist, query_lower) || contains_ci(&t.album, query_lower) || contains_ci(&t.genre, query_lower)
}

pub use orbis_types::catalog_keys::{build_shuffled_queue, contains_ci, fisher_yates_shuffle};

pub fn fresh_shuffle_seed() -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ 0xA076_1D64_78BD_642F
}

#[cfg(test)]
#[path = "library_logic_tests.rs"]
mod tests;
