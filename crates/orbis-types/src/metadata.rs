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
    /// Field name -> where its value came from (`tags`, `musicbrainz`, `itunes`, `acoustid`, `ai`, `user`, `measured`).
    #[serde(default)]
    pub field_sources: std::collections::BTreeMap<String, String>,
    /// How the catalog match was made; `None` when no catalog matched (or a record from before provenance).
    #[serde(default)]
    pub match_confidence: Option<MatchConfidence>,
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

/// Album fields that state facts (not prose), each shown with its source.
pub const ALBUM_FACT_FIELDS: &[&str] = &[
    "release_date",
    "record_label",
    "catalog_number",
    "country",
    "recording_studio",
    "release_type",
    "recording_period",
    "genres",
    "producers",
    "engineers",
    "personnel",
    "awards",
    "chart_peaks",
    "barcode",
    "copyright",
    "total_tracks",
    "total_discs",
];

/// Sources that come from the user's files, a catalog or the user; everything else (`ai`) is a guess.
pub fn is_verified_source(s: &str) -> bool {
    matches!(s, "tags" | "musicbrainz" | "itunes" | "acoustid" | "user" | "measured")
}

impl AlbumMetadata {
    /// Where `field` (a struct field name) came from, if recorded.
    pub fn source_of(&self, field: &str) -> Option<&str> {
        self.field_sources.get(field).map(String::as_str)
    }
}

impl TrackMetadata {
    pub fn source_of(&self, field: &str) -> Option<&str> {
        self.field_sources.get(field).map(String::as_str)
    }
}

/// How a record was matched to a catalog release, strongest first.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum MatchConfidence {
    /// By MusicBrainz id from the tags, or a release the user pinned.
    Exact,
    /// By acoustic fingerprint (AcoustID).
    Fingerprint,
    /// By artist/album text, checked against track count and year.
    Text,
    /// By the artist/album the AI recognised; the weakest catalog match.
    AiAssisted,
}

impl MatchConfidence {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Exact => "meta.match_exact",
            Self::Fingerprint => "meta.match_fingerprint",
            Self::Text => "meta.match_text",
            Self::AiAssisted => "meta.match_ai_assisted",
        }
    }
}

/// A catalog release chosen by the user.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PinnedRelease {
    /// `"musicbrainz"` or `"itunes"`.
    pub source: String,
    /// MusicBrainz release MBID, or the iTunes collection id as text.
    pub id: String,
}

/// Identifiers and release facts read from a file's tags at ingest (`track_tag_facts` table).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct TagFacts {
    /// MusicBrainz release (album) id, lowercase UUID.
    pub mb_release: Option<String>,
    /// MusicBrainz recording id.
    pub mb_recording: Option<String>,
    pub mb_work: Option<String>,
    pub isrc: Option<String>,
    pub barcode: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub total_tracks: Option<u16>,
    pub total_discs: Option<u16>,
}

/// A MusicBrainz id as it may appear in a request URL: lowercase 8-4-4-4-12 hex.
pub fn is_mbid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_digit() || matches!(c, 'a'..='f') })
}

#[cfg(test)]
mod tag_facts_tests {
    use super::is_mbid;

    #[test]
    fn mbid_shape_is_checked() {
        assert!(is_mbid("f5093c06-23e3-404f-aeaa-40f72885ee3a"));
        assert!(!is_mbid("abc"));
        assert!(!is_mbid("f5093c06-23e3-404f-aeaa/40f72885ee3a"));
        assert!(!is_mbid("f5093c0623e3-404f-aeaa-40f72885-ee3a"), "dashes in the wrong places");
        assert!(!is_mbid("F5093C06-23E3-404F-AEAA-40F72885EE3A"), "callers lowercase first");
    }
}
