mod artist;
mod facts;
#[cfg(test)]
mod tests;
mod track;

pub use artist::{ArtistEra, ArtistMetadata};
pub use facts::{ALBUM_FACT_FIELDS, MatchConfidence, PinnedRelease, TagFacts, is_mbid, is_verified_source};
pub use track::{OnlineTrackInfo, TrackMetadata};

use serde::{Deserialize, Deserializer, Serialize};

pub(super) fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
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
    // --- AI extras ---
    pub release_type: Option<String>,
    pub recording_period: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub awards: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub chart_peaks: Vec<String>,
    pub cultural_context: Option<String>,
    // --- Verified online data (iTunes / MusicBrainz / Cover Art Archive); shown in-app only, never written to files ---
    pub canonical_title: Option<String>,
    pub canonical_artist: Option<String>,
    /// Local copy of the downloaded front cover (app support `covers/`).
    pub cover_path: Option<String>,
    pub copyright: Option<String>,
    pub barcode: Option<String>,
    pub total_tracks: Option<u16>,
    pub total_discs: Option<u16>,
    pub musicbrainz_release_id: Option<String>,
    pub itunes_collection_id: Option<u64>,
    /// Where the verified fields came from, e.g. "iTunes" or "MusicBrainz".
    pub online_source: Option<String>,
    /// Library tracks matched to the verified tracklist (covers every album track, AI metadata or not).
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub online_tracks: Vec<OnlineTrackInfo>,
    /// The release's full tracklist in order (catalog when verified, else the AI's); `track_id` is set
    /// for entries the library holds.
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub tracklist: Vec<OnlineTrackInfo>,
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
    /// The release the user picked in "Wrong match?"; later runs fetch it by id and never search again.
    #[serde(default)]
    pub pinned_release: Option<PinnedRelease>,
}

impl AlbumMetadata {
    /// Where `field` (a struct field name) came from, if recorded.
    pub fn source_of(&self, field: &str) -> Option<&str> {
        self.field_sources.get(field).map(String::as_str)
    }
}
