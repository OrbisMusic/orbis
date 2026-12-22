mod album_gen;
mod artist_gen;
mod auto_enrich;
mod merge;
mod profile_cache;
mod release_picker;
mod renames;
mod track_gen;

pub use artist_gen::ArtistGenRequest;

use orbis_mcp::metadata_online::ReleaseCandidate;
use orbis_types::{AlbumMetadata, ArtistMetadata, ParsedLyrics, QueryHandle, QueryRequest, TrackMetadata, parse_lrc};
use profile_cache::ProfileCache;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const MAX_LOCAL_LYRICS_CACHE: usize = 512;
const MAX_PARSED_LYRICS_CACHE: usize = 2048;
/// Track profiles kept (each may carry lyrics).
const MAX_TRACK_META: usize = 4096;
const MAX_ALBUM_META: usize = 1024;
const MAX_ARTIST_META: usize = 1024;

#[derive(Default)]
pub struct MetadataUiState {
    pub(crate) albums: ProfileCache<AlbumMetadata, MAX_ALBUM_META>,
    tracks: ProfileCache<TrackMetadata, MAX_TRACK_META>,
    pub(crate) artists: ProfileCache<ArtistMetadata, MAX_ARTIST_META>,
    /// The background queue's progress, read while Settings › Library shows it.
    pub enrich_counts: Option<orbis_types::enrich::EnrichCounts>,
    /// Moves when the saved profiles are replaced as a whole: a lookup that began before merged into the old ones.
    epoch: u32,
    pub busy_artists: HashSet<String>,
    pub local_lyrics: HashMap<String, Option<(String, String)>>,
    pub parsed_lyrics: HashMap<String, (String, Arc<ParsedLyrics>)>,
    local_lyrics_order: VecDeque<String>,
    parsed_lyrics_order: VecDeque<String>,
    pub probing_lyrics: HashSet<String>,
    pub busy_albums: HashSet<String>,
    pub busy_tracks: HashSet<String>,
    /// The open track page's analyzer BPM/key `(id, bpm, key)`, read when it opens: shown when it has no AI profile.
    pub measured: Option<(String, Option<f32>, Option<String>)>,
    /// "Wrong match?" candidates: (cluster key, `None` while loading).
    pub release_picker: Option<(String, Option<Vec<ReleaseCandidate>>)>,
    pub cancels: HashMap<String, (Arc<AtomicBool>, u64, Vec<String>)>,
}

impl MetadataUiState {
    pub(crate) fn insert_local_lyrics(&mut self, track_id: String, val: Option<(String, String)>) {
        if self.local_lyrics.insert(track_id.clone(), val).is_none() {
            self.local_lyrics_order.push_back(track_id);
            while self.local_lyrics.len() > MAX_LOCAL_LYRICS_CACHE {
                if let Some(old) = self.local_lyrics_order.pop_front() {
                    self.local_lyrics.remove(&old);
                } else {
                    break;
                }
            }
        }
    }

    fn insert_parsed_lyrics(&mut self, track_id: String, val: (String, Arc<ParsedLyrics>)) {
        if self.parsed_lyrics.insert(track_id.clone(), val).is_none() {
            self.parsed_lyrics_order.push_back(track_id);
            while self.parsed_lyrics.len() > MAX_PARSED_LYRICS_CACHE {
                if let Some(old) = self.parsed_lyrics_order.pop_front() {
                    self.parsed_lyrics.remove(&old);
                } else {
                    break;
                }
            }
        }
    }

    /// Stores freshly generated metadata for display (its task laid the analyzer's measurements over it: [`with_measured`]).
    pub fn insert_track_meta(&mut self, m: TrackMetadata) {
        self.tracks.insert(m.track_id.clone(), m);
    }

    /// The profile of a track already read (a row that showed it); `None` when it has none or was not read.
    pub fn track_meta(&self, id: &str) -> Option<&TrackMetadata> {
        self.tracks.get(id)
    }

    /// The read of `ids` answered with `found` (their profiles); a profile generated meanwhile is kept.
    fn track_meta_landed(&mut self, ids: &[String], found: HashMap<String, TrackMetadata>) {
        for (id, m) in &found {
            if self.tracks.get(id).is_none()
                && let Some(raw) = m.lyrics_lrc.as_deref().filter(|s| !s.trim().is_empty())
            {
                let src = m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
                self.insert_parsed_lyrics(id.clone(), (src, Arc::new(parse_lrc(raw))));
            }
        }
        self.tracks.landed(ids, found);
    }

    /// A restore replaces every saved profile: what was read before is worth nothing.
    pub(crate) fn forget_profiles(&mut self) {
        (self.albums, self.tracks, self.artists) = Default::default();
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn refresh_parsed_lyrics(&mut self, track_id: &str) {
        let found = self
            .tracks
            .get(track_id)
            .and_then(|m| {
                m.lyrics_lrc.as_deref().filter(|s| !s.trim().is_empty()).map(|r| (r.to_string(), m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into())))
            })
            .or_else(|| self.local_lyrics.get(track_id).and_then(Clone::clone));
        match found {
            Some((raw, src)) => self.insert_parsed_lyrics(track_id.to_string(), (src, Arc::new(parse_lrc(&raw)))),
            None => {
                self.parsed_lyrics.remove(track_id);
            }
        }
    }
}

/// Lays the analyzer's measured BPM/key over freshly generated profiles; run it in the generating task.
async fn with_measured(queries: &QueryHandle, profiles: &mut [TrackMetadata]) {
    for m in profiles {
        if let Some(Some((bpm, key))) = queries.ask(|r| QueryRequest::Measured(m.track_id.clone(), r)).await {
            m.apply_measured(bpm, key);
        }
    }
}

/// The dossier saved for an album key.
async fn saved_album(queries: &QueryHandle, cluster_key: &str) -> Option<AlbumMetadata> {
    queries.ask(|r| QueryRequest::AlbumMeta(vec![cluster_key.to_string()], r)).await?.remove(cluster_key)
}

async fn lyrics_of(queries: &QueryHandle, batch: &[orbis_types::Track]) -> HashMap<String, (String, String)> {
    let mut found = HashMap::new();
    for t in batch {
        if let Some(l) = queries.ask(|r| QueryRequest::LocalLyrics(t.audio_path.clone(), r)).await {
            found.insert(t.id.clone(), l);
        }
    }
    found
}

impl crate::state::OrbisApp {
    fn stop_metadata_ai(&mut self, cancel_key: &str, cx: &mut gpui::Context<'_, Self>) {
        if let Some((flag, toast_id, extra_tracks)) = self.engine_ui.meta.cancels.remove(cancel_key) {
            flag.store(true, Ordering::Relaxed);
            for id in extra_tracks {
                self.engine_ui.meta.busy_tracks.remove(&id);
            }
            self.resolve_toast(toast_id, crate::toast::ToastKind::Blank, crate::i18n::t(self.session.locale, "common.cancel"));
        }
        self.invalidate_each(crate::region_views::Dirty::meta(), cx);
    }

    pub fn stop_track_metadata_ai(&mut self, track_id: &str, cx: &mut gpui::Context<'_, Self>) {
        self.engine_ui.meta.busy_tracks.remove(track_id);
        self.stop_metadata_ai(&format!("track:{track_id}"), cx);
    }

    pub fn stop_album_metadata_ai(&mut self, cluster_key: &str, cx: &mut gpui::Context<'_, Self>) {
        self.engine_ui.meta.busy_albums.remove(cluster_key);
        self.stop_metadata_ai(&format!("album:{cluster_key}"), cx);
    }

    pub fn stop_artist_metadata_ai(&mut self, key: &str, cx: &mut gpui::Context<'_, Self>) {
        self.engine_ui.meta.busy_artists.remove(key);
        self.stop_metadata_ai(&format!("artist:{key}"), cx);
    }
}
