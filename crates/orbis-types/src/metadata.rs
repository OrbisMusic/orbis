use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct MetadataCredit {
    pub name: String,
    pub role: String,
    pub instrument: Option<String>,
}

/// Comprehensive AI-enriched / editorial album dossier stored per album `cluster_key`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AlbumMetadata {
    pub cluster_key: String,
    pub album_title: String,
    pub artist: String,
    pub release_date: Option<String>,
    pub record_label: Option<String>,
    pub catalog_number: Option<String>,
    pub country: Option<String>,
    pub recording_studio: Option<String>,
    pub edition_notes: Option<String>,
    pub genres: Vec<String>,
    pub styles: Vec<String>,
    pub moods: Vec<String>,
    pub producers: Vec<String>,
    pub engineers: Vec<String>,
    pub personnel: Vec<MetadataCredit>,
    pub review_summary: String,
    pub production_notes: Option<String>,
    pub highlights: Vec<String>,
    pub similar_artists: Vec<String>,
    pub generated_by: String,
    pub updated_at_unix: u64,
}

/// Comprehensive AI-enriched track metadata including musical analysis, credits, liner notes, and lyrics.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct TrackMetadata {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub release_year: Option<u16>,
    pub genre: Option<String>,
    pub subgenres: Vec<String>,
    pub moods: Vec<String>,
    pub bpm: Option<f32>,
    pub musical_key: Option<String>,
    pub energy: Option<u8>,
    pub language: Option<String>,
    pub is_instrumental: bool,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    pub producers: Vec<String>,
    pub performers: Vec<MetadataCredit>,
    pub instrumentation: Vec<String>,
    pub sonic_profile: String,
    pub liner_notes: String,
    pub lyrics_lrc: Option<String>,
    pub lyrics_source: Option<String>,
    pub generated_by: String,
    pub updated_at_unix: u64,
}

impl TrackMetadata {
    pub fn has_lyrics(&self) -> bool {
        self.lyrics_lrc.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}
