mod album_gen;
mod artist_gen;
mod auto_enrich;
mod merge;
mod release_picker;
mod renames;
mod track_gen;

pub use artist_gen::ArtistGenRequest;
pub(crate) use auto_enrich::AutoEnrichSession;

use orbis_mcp::metadata_online::ReleaseCandidate;
use orbis_types::{AlbumMetadata, ArtistMetadata, ParsedLyrics, QueryHandle, QueryRequest, TrackMetadata, parse_lrc};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const MAX_LOCAL_LYRICS_CACHE: usize = 512;
const MAX_PARSED_LYRICS_CACHE: usize = 2048;
/// Track profiles kept: read by id as rows show, never the whole library (each may carry lyrics).
const MAX_TRACK_META: usize = 4096;

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    /// The track profiles read so far (`checked`), at most `MAX_TRACK_META`; a checked id without one has none.
    track_meta: HashMap<String, TrackMetadata>,
    track_meta_checked: HashSet<String>,
    track_meta_inflight: HashSet<String>,
    /// Ids a render looked up that were never read (`lookup_track_meta`); `take_track_meta_missed` sends them.
    track_meta_missed: std::cell::RefCell<Vec<String>>,
    pub artist_meta: HashMap<String, ArtistMetadata>,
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
        self.make_room_for_track_meta();
        self.track_meta_checked.insert(m.track_id.clone());
        self.track_meta.insert(m.track_id.clone(), m);
    }

    /// The profile of a track already read (`ensure_track_meta`, or a row that showed); `None` when it has none or
    /// was not read.
    pub fn track_meta(&self, id: &str) -> Option<&TrackMetadata> {
        self.track_meta.get(id)
    }

    /// Like [`Self::track_meta`] from a render: an id never read is noted for the event loop to read
    /// (`OrbisApp::ask_track_meta`); true in `.1` when it is the first note since the last send (wake the loop).
    pub fn lookup_track_meta(&self, id: &str) -> (Option<&TrackMetadata>, bool) {
        if self.track_meta_checked.contains(id) || self.track_meta_inflight.contains(id) {
            return (self.track_meta.get(id), false);
        }
        let mut missed = self.track_meta_missed.borrow_mut();
        if missed.iter().any(|m| m == id) {
            return (None, false);
        }
        missed.push(id.to_owned());
        (None, missed.len() == 1)
    }

    /// The ids renders missed, marked in flight: the caller reads them and hands them to [`Self::track_meta_landed`].
    pub(crate) fn take_track_meta_missed(&mut self) -> Vec<String> {
        let ids: Vec<String> = std::mem::take(self.track_meta_missed.get_mut())
            .into_iter()
            .filter(|id| !self.track_meta_checked.contains(id) && !self.track_meta_inflight.contains(id))
            .collect();
        self.track_meta_inflight.extend(ids.iter().cloned());
        ids
    }

    /// The read of `ids` answered with `found` (their profiles); a profile generated meanwhile is kept.
    pub(crate) fn track_meta_landed(&mut self, ids: &[String], found: HashMap<String, TrackMetadata>) {
        self.make_room_for_track_meta();
        for id in ids {
            self.track_meta_inflight.remove(id);
            self.track_meta_checked.insert(id.clone());
        }
        for (id, m) in found {
            if self.track_meta.contains_key(&id) {
                continue;
            }
            if let Some(raw) = m.lyrics_lrc.as_deref().filter(|s| !s.trim().is_empty()) {
                let src = m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
                let parsed = Arc::new(parse_lrc(raw));
                self.insert_parsed_lyrics(id.clone(), (src, parsed));
            }
            self.track_meta.insert(id, m);
        }
    }

    /// Past the cap everything read is forgotten: the rows on screen are read again on their next render.
    fn make_room_for_track_meta(&mut self) {
        if self.track_meta_checked.len() >= MAX_TRACK_META {
            self.track_meta.clear();
            self.track_meta_checked.clear();
        }
    }

    /// The album and artist profiles the catalog had at launch (`LocalCatalog::window_reads`); track profiles are
    /// read by id as they show.
    pub fn from_reads(album_meta: HashMap<String, AlbumMetadata>, artist_meta: HashMap<String, ArtistMetadata>) -> Self {
        Self { album_meta, artist_meta, ..Default::default() }
    }

    pub fn refresh_parsed_lyrics(&mut self, track_id: &str) {
        let found = self
            .track_meta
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
