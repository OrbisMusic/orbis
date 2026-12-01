use crate::album_card::AlbumCardData;
use crate::library_logic::{group_albums, norm_key, track_matches_query};
use orbis_catalog::{AudioFormat, build_download_path, default_downloads_dir};
use orbis_types::{SearchHit, SearchHitKind, Track};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct OfflineCache {
    query_norm: String,
    tracks_rev: u64,
    hits_rev: u64,
    /// Shared by every result row's click handler, so it must be cheap to clone (a broad query matches millions).
    pub track_ids: std::sync::Arc<[String]>,
    pub(crate) albums: Vec<AlbumCardData>,
    pub artists: Vec<String>,
    /// The match for the newest query; big libraries scan on a worker and the previous results stay meanwhile.
    build: crate::bg_cache::BgCache<OfflineMatches>,
}

/// Library matches of one query: ids only, so a result from an older query or catalog is safe to show.
#[derive(Debug, Default)]
pub(crate) struct OfflineMatches {
    track_ids: std::sync::Arc<[String]>,
    albums: Vec<AlbumCardData>,
    artists: Vec<String>,
}

impl OfflineCache {
    pub fn clear(&mut self) {
        self.query_norm.clear();
        self.track_ids = Default::default();
        self.albums.clear();
        self.artists.clear();
    }

    pub fn sync(
        &mut self,
        tracks: &std::sync::Arc<Vec<Track>>,
        track_index: &HashMap<String, usize>,
        offline_hits: &[SearchHit],
        query: &str,
        tracks_rev: u64,
        hits_rev: u64,
    ) {
        let q = query.trim().to_lowercase();
        if self.query_norm == q && self.tracks_rev == tracks_rev && self.hits_rev == hits_rev {
            return;
        }
        if q.is_empty() {
            self.clear();
            (self.tracks_rev, self.hits_rev) = (tracks_rev, hits_rev);
            return;
        }
        let key = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); (&q, tracks_rev, hits_rev).hash(&mut h); h.finish() };
        let inline = tracks.len() < crate::bg_cache::BG_MIN_ITEMS;
        let Some(m) = self.build.try_get(key, 0, inline, || {
            let hits: Vec<usize> = offline_hits
                .iter()
                .filter(|h| h.kind == SearchHitKind::Track)
                .filter_map(|h| track_index.get(&h.id).copied())
                .collect();
            let (tracks, q) = (std::sync::Arc::clone(tracks), q.clone());
            move || offline_matches(&tracks, &hits, &q)
        }) else { return };
        (self.query_norm, self.tracks_rev, self.hits_rev) = (q, tracks_rev, hits_rev);
        self.track_ids = std::sync::Arc::clone(&m.track_ids);
        self.albums = m.albums.clone();
        self.artists = m.artists.clone();
    }
}

/// Index hits first (`hits`: track positions), then every other track matching `q` (trimmed, lowercased).
pub(crate) fn offline_matches(tracks: &[Track], hits: &[usize], q: &str) -> OfflineMatches {
    let mut seen_ids = HashSet::new();
    let mut matched: Vec<&Track> = Vec::new();
    for tr in hits.iter().filter_map(|&i| tracks.get(i)) {
        if seen_ids.insert(tr.id.as_str()) { matched.push(tr); }
    }
    for tr in tracks {
        if track_matches_query(tr, q) && seen_ids.insert(tr.id.as_str()) {
            matched.push(tr);
        }
    }
    let albums = group_albums(&matched)
        .into_iter()
        .take(6)
        .map(|g| AlbumCardData {
            key: g.key,
            lead_id: g.lead.id.clone(),
            album: g.lead.album.clone(),
            artist: g.lead.artist.clone(),
            cover_path: g.lead.cover_path.clone(),
            track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
        })
        .collect();
    let mut artist_seen = HashSet::new();
    let mut artists = Vec::new();
    for tr in &matched {
        let low = tr.artist.to_lowercase();
        if low.contains(q) && artist_seen.insert(low) {
            artists.push(tr.artist.clone());
            if artists.len() >= 8 { break; }
        }
    }
    OfflineMatches { track_ids: matched.iter().map(|t| t.id.clone()).collect(), albums, artists }
}

#[derive(Debug, Clone, Default)]
pub struct LocalLibraryIndex {
    tracks_rev: u64,
    built: bool,
    base_dir: PathBuf,
    by_path: HashMap<PathBuf, String>,
    by_title: HashMap<String, Vec<(String, String)>>,
}

impl LocalLibraryIndex {
    #[cfg(test)]
    pub fn from_tracks(tracks: &[Track], base_dir: PathBuf, tracks_rev: u64) -> Self {
        let mut idx = Self { base_dir, ..Default::default() };
        idx.rebuild(tracks, tracks_rev);
        idx
    }

    pub fn sync(&mut self, tracks: &[Track], tracks_rev: u64) {
        if self.built && self.tracks_rev == tracks_rev {
            return;
        }
        if self.base_dir.as_os_str().is_empty() {
            self.base_dir = default_downloads_dir();
        }
        self.rebuild(tracks, tracks_rev);
    }

    /// Frees the maps (and their capacity) once the Search page is left.
    pub fn release(&mut self) {
        if self.built {
            *self = Self::default();
        }
    }

    fn rebuild(&mut self, tracks: &[Track], tracks_rev: u64) {
        self.by_path.clear();
        self.by_title.clear();
        self.by_path.reserve(tracks.len());
        for tr in tracks {
            self.by_path.insert(tr.audio_path.clone(), tr.id.clone());
            let nt = norm_key(&tr.title);
            if nt.len() >= 3 {
                self.by_title
                    .entry(nt)
                    .or_default()
                    .push((norm_key(&tr.artist), tr.id.clone()));
            }
        }
        self.tracks_rev = tracks_rev;
        self.built = true;
    }

    pub fn find_existing(
        &self,
        artist: &str,
        album: &str,
        title: &str,
        track_num: Option<u16>,
        format: &AudioFormat,
    ) -> Option<&str> {
        if !self.base_dir.as_os_str().is_empty()
            && let Ok(expected) = build_download_path(&self.base_dir, artist, album, title, track_num, format.extension())
            && let Some(id) = self.by_path.get(&expected)
        {
            return Some(id.as_str());
        }
        let n_title = norm_key(title);
        if n_title.len() < 3 {
            return None;
        }
        let n_artist = norm_key(artist);
        self.by_title.get(&n_title)?.iter().find_map(|(a, id)| {
            (n_artist.is_empty() || a == &n_artist).then_some(id.as_str())
        })
    }
}
