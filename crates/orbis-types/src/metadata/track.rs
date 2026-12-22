use super::{MatchConfidence, MetadataCredit, deserialize_null_default};
use serde::{Deserialize, Serialize};

/// One library track matched to a verified online tracklist entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct OnlineTrackInfo {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub track_id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub title: String,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub isrc: Option<String>,
}

/// Comprehensive AI-enriched track metadata including musical analysis, credits, liner notes, and lyrics.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TrackMetadata {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub track_id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub artist: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub album: String,
    pub release_year: Option<u16>,
    pub genre: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub subgenres: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub moods: Vec<String>,
    pub bpm: Option<f32>,
    pub musical_key: Option<String>,
    pub energy: Option<u8>,
    pub language: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub is_instrumental: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub composers: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub lyricists: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub producers: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub performers: Vec<MetadataCredit>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub instrumentation: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub sonic_profile: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub liner_notes: String,
    pub lyrics_lrc: Option<String>,
    pub lyrics_source: Option<String>,
    // --- AI extras ---
    pub time_signature: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub lyrical_themes: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub featured_artists: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub arrangers: Vec<String>,
    /// Original performer when this is a cover version.
    pub original_artist: Option<String>,
    // --- Verified online data; shown in-app only ---
    pub canonical_title: Option<String>,
    /// Real release the recording belongs to (replaces placeholder album tags such as "Local Library").
    pub canonical_album: Option<String>,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub isrc: Option<String>,
    pub cover_path: Option<String>,
    pub online_source: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub generated_by: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub updated_at_unix: u64,
    /// Field name -> where its value came from (`tags`, `musicbrainz`, `itunes`, `acoustid`, `ai`, `user`, `measured`).
    #[serde(default)]
    pub field_sources: std::collections::BTreeMap<String, String>,
    /// How the catalog match was made; `None` when no catalog matched (or a record from before provenance).
    #[serde(default)]
    pub match_confidence: Option<MatchConfidence>,
}

impl TrackMetadata {
    /// Whether better lyrics are worth looking for: none, untimed ones, or an AI's, whose words and times are from memory.
    pub fn wants_lyrics(&self) -> bool {
        self.lyrics_source.as_deref().is_some_and(|s| s.starts_with("AI")) || !self.has_timed_lyrics()
    }

    /// Whether the lyrics can run as karaoke.
    pub fn has_timed_lyrics(&self) -> bool {
        self.lyrics_lrc.as_deref().is_some_and(|l| crate::parse_lrc(l).synced)
    }

    pub fn has_lyrics(&self) -> bool {
        self.lyrics_lrc.as_deref().is_some_and(|s| !s.trim().is_empty())
    }

    pub fn source_of(&self, field: &str) -> Option<&str> {
        self.field_sources.get(field).map(String::as_str)
    }

    /// Lays the analyzer's measurements over the profile: the measured BPM wins over the AI guess; the measured key
    /// (less stable than BPM) only fills a missing one.
    pub fn apply_measured(&mut self, bpm: Option<f32>, key: Option<String>) {
        if bpm.is_some() {
            self.bpm = bpm;
            self.field_sources.insert("bpm".into(), "measured".into());
        }
        if self.musical_key.as_deref().is_none_or(|k| k.trim().is_empty()) && key.is_some() {
            self.musical_key = key;
            self.field_sources.insert("musical_key".into(), "measured".into());
        }
    }
}
