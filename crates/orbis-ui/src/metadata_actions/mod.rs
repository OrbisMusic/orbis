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
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub track_meta: HashMap<String, TrackMetadata>,
    pub artist_meta: HashMap<String, ArtistMetadata>,
    pub busy_artists: HashSet<String>,
    pub local_lyrics: HashMap<String, Option<(String, String)>>,
    pub parsed_lyrics: HashMap<String, (String, Arc<ParsedLyrics>)>,
    pub probing_lyrics: HashSet<String>,
    pub busy_albums: HashSet<String>,
    pub busy_tracks: HashSet<String>,
    /// The open track page's analyzer BPM/key `(id, bpm, key)`, read when it opens: shown when it has no AI profile.
    pub measured: Option<(String, Option<f32>, Option<String>)>,
    /// "Wrong match?" candidates: (cluster key, `None` while loading).
    pub release_picker: Option<(String, Option<Vec<ReleaseCandidate>>)>,
}

impl MetadataUiState {
    /// Stores freshly generated metadata for display (its task laid the analyzer's measurements over it: [`with_measured`]).
    pub fn insert_track_meta(&mut self, m: TrackMetadata) {
        self.track_meta.insert(m.track_id.clone(), m);
    }

    /// The profiles the catalog had at launch (`LocalCatalog::window_reads`; tracks with the analyzer's measurements).
    pub fn from_reads(
        album_meta: HashMap<String, AlbumMetadata>,
        artist_meta: HashMap<String, ArtistMetadata>,
        track_meta: HashMap<String, TrackMetadata>,
    ) -> Self {
        let mut parsed_lyrics = HashMap::new();
        for (id, tm) in &track_meta {
            if let Some(ref raw) = tm.lyrics_lrc
                && !raw.trim().is_empty()
            {
                let src = tm.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
                parsed_lyrics.insert(id.clone(), (src, Arc::new(parse_lrc(raw))));
            }
        }
        Self { album_meta, artist_meta, track_meta, parsed_lyrics, ..Default::default() }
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
            Some((raw, src)) => {
                self.parsed_lyrics.insert(track_id.to_string(), (src, Arc::new(parse_lrc(&raw))));
            }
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
