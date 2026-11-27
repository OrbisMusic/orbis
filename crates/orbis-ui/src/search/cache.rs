use crate::album_card::AlbumCardData;
use crate::library_logic::{group_albums_refs, track_matches_query};
use orbis_catalog::{AudioFormat, build_download_path, default_downloads_dir};
use orbis_types::{SearchHit, SearchHitKind, Track};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct OfflineCache {
    query_norm: String,
    tracks_rev: u64,
    hits_rev: u64,
    pub track_ids: Vec<String>,
    pub(crate) albums: Vec<AlbumCardData>,
    pub artists: Vec<String>,
}

impl OfflineCache {
    pub fn clear(&mut self) {
        self.query_norm.clear();
        self.track_ids.clear();
        self.albums.clear();
        self.artists.clear();
    }

    pub fn sync(
        &mut self,
        tracks: &[Track],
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
        self.query_norm = q.clone();
        self.tracks_rev = tracks_rev;
        self.hits_rev = hits_rev;
        self.track_ids.clear();
        self.albums.clear();
        self.artists.clear();
        if q.is_empty() {
            return;
        }

        let mut seen_ids = HashSet::new();
        let mut matched: Vec<&Track> = Vec::new();
        for hit in offline_hits {
            if hit.kind == SearchHitKind::Track
                && let Some(&idx) = track_index.get(&hit.id)
                && let Some(tr) = tracks.get(idx)
                && seen_ids.insert(tr.id.as_str())
            {
                matched.push(tr);
            }
        }
        for tr in tracks {
            if track_matches_query(tr, &q) && seen_ids.insert(tr.id.as_str()) {
                matched.push(tr);
            }
        }

        self.track_ids = matched.iter().map(|t| t.id.clone()).collect();
        self.albums = group_albums_refs(&matched)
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
        for tr in &matched {
            let low = tr.artist.to_lowercase();
            if low.contains(&q) && artist_seen.insert(low) {
                self.artists.push(tr.artist.clone());
                if self.artists.len() >= 8 {
                    break;
                }
            }
        }
    }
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

pub fn norm_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn match_library_track<'a>(
    tracks: &'a [Track],
    base_dir: &Path,
    artist: &str,
    album: &str,
    title: &str,
    track_num: Option<u16>,
    format: &AudioFormat,
) -> Option<&'a Track> {
    let idx = LocalLibraryIndex::from_tracks(tracks, base_dir.to_path_buf(), 0);
    let id = idx.find_existing(artist, album, title, track_num, format)?;
    tracks.iter().find(|t| t.id == id)
}
