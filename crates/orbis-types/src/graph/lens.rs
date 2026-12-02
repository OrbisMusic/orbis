use super::CurationState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct LensCriteria {
    pub include_genres: Vec<String>,
    pub exclude_genres: Vec<String>,
    pub include_formats: Vec<String>,
    pub exclude_formats: Vec<String>,
    pub include_tags: Vec<String>,
    pub exclude_tags: Vec<String>,
    pub credit_person: Option<String>,
    pub min_lra: Option<f32>,
    pub min_dr: Option<f32>,
    pub min_sample_rate: Option<u32>,
    /// Inclusive release/recording year range from the file's date tags.
    pub min_year: Option<u16>,
    pub max_year: Option<u16>,
    /// Inclusive measured-tempo range; unanalysed tracks never match.
    pub min_bpm: Option<f32>,
    pub max_bpm: Option<f32>,
    /// Measured keys as stored by analysis ("A minor", "C# major"); a track matches any of them.
    pub keys: Vec<String>,
    pub label: Option<String>,
    pub curation: Option<CurationState>,
    pub exclude_hidden: bool,
    pub online_only: bool,
    pub query: Option<String>,
    pub limit: usize,
}

/// "Am", "F#m", "Bbmin", "C", "Eb-major" -> the analysis spelling ("A minor", "D# major"; flats become sharps).
pub fn parse_key_token(raw: &str) -> Option<String> {
    const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let mut chars = raw.chars();
    let base = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (shift, mode) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        // After the note letter a 'b' can only be a flat: mode words start with 'm'.
        Some('b') => (11, &rest[1..]),
        _ => (0, rest),
    };
    let mode = mode.trim_start_matches(['-', '_', ' ']).to_ascii_lowercase();
    let minor = match mode.as_str() {
        "" | "maj" | "major" => false,
        "m" | "min" | "minor" => true,
        _ => return None,
    };
    Some(format!("{} {}", SHARPS[(base + shift) % 12], if minor { "minor" } else { "major" }))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LensBookmark {
    pub id: String,
    pub name: String,
    pub criteria: LensCriteria,
    pub created_at: u64,
}

impl LensCriteria {
    pub fn bounded_limit(&self) -> usize {
        if self.limit == 0 { 25 } else { self.limit.min(100) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FacetBucket {
    pub label: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct LensResult {
    pub total_tracks: u64,
    pub track_ids: Vec<String>,
    pub genres: Vec<FacetBucket>,
    pub formats: Vec<FacetBucket>,
    pub sample_rates: Vec<FacetBucket>,
    pub lra_buckets: Vec<FacetBucket>,
    /// Measured musical keys of the matching tracks.
    #[serde(default)]
    pub keys: Vec<FacetBucket>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SearchHitKind {
    Track,
    Album,
    Artist,
    Work,
    Credit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchHit {
    pub kind: SearchHitKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub score: f32,
}
