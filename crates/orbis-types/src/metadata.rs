use serde::{Deserialize, Deserializer, Serialize};

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct MetadataCredit {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub role: String,
    pub instrument: Option<String>,
}

/// Comprehensive AI-enriched / editorial album dossier stored per album `cluster_key`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AlbumMetadata {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub cluster_key: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub album_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub artist: String,
    pub release_date: Option<String>,
    pub record_label: Option<String>,
    pub catalog_number: Option<String>,
    pub country: Option<String>,
    pub recording_studio: Option<String>,
    pub edition_notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub styles: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub moods: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub producers: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub engineers: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub personnel: Vec<MetadataCredit>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub review_summary: String,
    pub production_notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub highlights: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub similar_artists: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub generated_by: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub updated_at_unix: u64,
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
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub generated_by: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub updated_at_unix: u64,
}

impl TrackMetadata {
    pub fn has_lyrics(&self) -> bool {
        self.lyrics_lrc
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    }
}
