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
}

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
}

impl TrackMetadata {
    pub fn has_lyrics(&self) -> bool {
        self.lyrics_lrc.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

/// Artist dossier: verified facts (MusicBrainz / Wikidata / Wikipedia) plus an AI-written profile.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ArtistMetadata {
    /// Library artist key (`ArtistGroup::key`).
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub artist_key: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub name: String,
    // --- Verified ---
    pub canonical_name: Option<String>,
    /// "Person", "Group", "Orchestra", ...
    pub artist_type: Option<String>,
    pub country: Option<String>,
    pub origin: Option<String>,
    pub active_from: Option<String>,
    pub active_until: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub members: Vec<String>,
    /// AI-known group lineup with each member's role/instrument (members above are the verified names).
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub lineup: Vec<MetadataCredit>,
    /// Wikipedia lead paragraph(s).
    pub wiki_extract: Option<String>,
    pub wiki_url: Option<String>,
    /// Local copy of the downloaded portrait (app support `artists/`).
    pub image_path: Option<String>,
    pub image_credit: Option<String>,
    pub official_url: Option<String>,
    pub musicbrainz_id: Option<String>,
    pub wikidata_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub online_genres: Vec<String>,
    pub online_source: Option<String>,
    // --- AI ---
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub tagline: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub biography: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub musical_signature: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub eras: Vec<ArtistEra>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub key_influences: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub influenced: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub essential_albums: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub signature_tracks: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub similar_artists: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub fun_facts: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub listening_notes: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub generated_by: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub updated_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ArtistEra {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub period: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub summary: String,
}
