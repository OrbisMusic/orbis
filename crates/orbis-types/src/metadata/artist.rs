use super::{MatchConfidence, MetadataCredit, deserialize_null_default};
use serde::{Deserialize, Serialize};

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
