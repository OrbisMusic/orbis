use serde::{Deserialize, Serialize};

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
    #[serde(default)]
    pub track_number: Option<u16>,
    #[serde(default)]
    pub disc_number: Option<u16>,
    #[serde(default)]
    pub album_artist: Option<String>,
}

/// A MusicBrainz id as it may appear in a request URL: lowercase 8-4-4-4-12 hex.
pub fn is_mbid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_digit() || matches!(c, 'a'..='f') })
}
