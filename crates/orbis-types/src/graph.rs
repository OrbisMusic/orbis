use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum CurationState {
    Favorite,
    #[default]
    Standard,
    Hidden,
}

impl CurationState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Favorite => "favorite",
            Self::Standard => "standard",
            Self::Hidden => "hidden",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "favorite" | "fav" => Self::Favorite,
            "hidden" | "hide" => Self::Hidden,
            _ => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CreditRole {
    Composer,
    Conductor,
    Soloist,
    Mastering,
    Producer,
    Engineer,
    Label,
    Orchestra,
    Performer,
    Arranger,
}

impl CreditRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Composer => "composer",
            Self::Conductor => "conductor",
            Self::Soloist => "soloist",
            Self::Mastering => "mastering",
            Self::Producer => "producer",
            Self::Engineer => "engineer",
            Self::Label => "label",
            Self::Orchestra => "orchestra",
            Self::Performer => "performer",
            Self::Arranger => "arranger",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "composer" => Self::Composer,
            "conductor" => Self::Conductor,
            "soloist" => Self::Soloist,
            "mastering" => Self::Mastering,
            "producer" => Self::Producer,
            "label" => Self::Label,
            "orchestra" => Self::Orchestra,
            "performer" => Self::Performer,
            "arranger" => Self::Arranger,
            _ => Self::Engineer,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Credit {
    pub track_id: String,
    pub person: String,
    pub role: CreditRole,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Work {
    pub id: String,
    pub title: String,
    pub composer: String,
    pub catalog_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Movement {
    pub work_id: String,
    pub index: u16,
    pub title: String,
    pub track_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct AlbumGraphDetails {
    pub works: Vec<(Work, Vec<Movement>)>,
    pub credits: Vec<Credit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlbumEdition {
    pub cluster_key: String,
    pub album_title: String,
    pub artist: String,
    pub edition_label: String,
    pub format: String,
    pub sample_rate: u32,
    pub bit_depth: u8,
    pub is_dsd: bool,
    pub track_ids: Vec<String>,
    pub avg_lra: Option<f32>,
    #[serde(default)]
    pub avg_dr: Option<f32>,
    #[serde(default)]
    pub avg_lufs: Option<f32>,
    /// Loudness/dynamics per track, aligned with `track_ids` (None = not analysed yet).
    #[serde(default)]
    pub track_stats: Vec<TrackStat>,
    pub preferred: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct TrackStat {
    pub lufs: Option<f32>,
    pub dr: Option<f32>,
    pub true_peak_dbtp: Option<f32>,
}

mod lens;
pub use lens::{FacetBucket, LensBookmark, LensCriteria, LensResult, SearchHit, SearchHitKind, parse_key_token};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackAnalysis {
    pub track_id: String,
    pub integrated_lufs: f32,
    pub true_peak_dbtp: f32,
    pub loudness_range_lu: f32,
    #[serde(default)]
    pub dr_score: Option<f32>,
    pub waveform_256: Vec<u8>,
    /// Raw Orbit Radio features (`orbis_analysis::EMBEDDING_DIM` floats, see `orbit_matrix`; legacy rows hold 64 Log-Mel).
    pub mel_64: Vec<f32>,
    /// Measured from the audio (stratum-dsp); `None` when not confident.
    #[serde(default)]
    pub bpm: Option<f32>,
    #[serde(default)]
    pub musical_key: Option<String>,
}
