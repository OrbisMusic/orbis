pub mod ai;
pub mod control;
pub mod deck;
pub mod graph;
pub mod lyrics;
pub mod metadata;
pub mod signal;
pub mod speaker;
pub mod version;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use ai::{AiApiProvider, AiCliKind, AiCliModelPref, AiEngineConfig, AiEngineMode};
pub use lyrics::{LyricLine, LyricWord, ParsedLyrics, parse_lrc};
pub use metadata::{AlbumMetadata, ArtistEra, ArtistMetadata, MetadataCredit, OnlineTrackInfo, TrackMetadata};

pub use control::{
    AudioTargetInfo, CoreEvent, CoreSnapshot, DeviceAudioProfile, GearProfile, MeterTapSnapshot,
    OrbisCommand, OrbisResponse, PairedDevice, PlaybackPolicy, TagDiff, TagPatch,
};
pub use deck::{ColorMode, DeckThemeId, LayoutSlots, LocaleId};
pub use graph::{
    AlbumEdition, TrackStat, AlbumGraphDetails, Credit, CreditRole, CurationState, FacetBucket, LensBookmark,
    LensCriteria, LensResult, Movement, SearchHit, SearchHitKind, TrackAnalysis, Work,
};
pub use signal::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, LoudnessNormMode, MAX_PEQ_BANDS,
    PeqBand, PeqFilterKind, StreamMode, UpsampleMode, VolumeMode,
};
pub use speaker::{DsdModulatorMode, SpeakerSetupConfig};
pub use version::{
    APP_VERSION, CHANGELOG_MD, ChangelogEntry, is_newer_version, parse_changelog_entries,
    parse_latest_version_from_changelog,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub album: String,
    pub artist: String,
    pub genre: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub bit_depth: u8,
    pub format: String,
    pub is_lossy: bool,
    pub is_dsd: bool,
    pub wave: Vec<u8>,
    pub cover_path: Option<PathBuf>,
    pub audio_path: PathBuf,
}

/// Album names the scanner (or taggers) use when a file has no real album tag.
const PLACEHOLDER_ALBUMS: [&str; 3] = ["local library", "unknown album", "unknown"];

impl Track {
    /// False for untagged files (scanner placeholder "Local Library"); those are singles, not one giant album.
    pub fn has_album(&self) -> bool {
        let a = self.album.trim();
        !a.is_empty() && !PLACEHOLDER_ALBUMS.iter().any(|p| a.eq_ignore_ascii_case(p))
    }

    /// First of a multi-value genre ("Jazz; Bossa Nova" -> "Jazz").
    pub fn primary_genre(&self) -> &str {
        self.genre.split(';').next().unwrap_or("").trim()
    }

    /// Album identity. Tracks without a real album get a key of their own, so they never cluster together.
    pub fn cluster_key(&self) -> String {
        let norm = |s: &str| {
            let base = s.split(['(', '[']).next().unwrap_or(s);
            base.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        };
        if !self.has_album() {
            return format!("{}::#{}", norm(&self.artist), self.id);
        }
        format!("{}::{}", norm(&self.artist), norm(&self.album))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mix {
    pub first: String,
    pub last: String,
    pub genre: String,
    pub description: String,
    pub ids: Vec<String>,
    pub cover_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Playlist {
    pub key: String,
    pub name: String,
    pub songs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayHistoryEntry {
    pub id: u64,
    pub track_id: String,
    pub played_at_unix: u64,
    pub played_pct: u8,
    pub duration: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ListenLaterKind {
    Track,
    Album,
    Artist,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListenLaterItem {
    pub kind: ListenLaterKind,
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub added_at_unix: u64,
}

/// A saved view (Roon-style bookmark): `route` is the UI location, `title`/`subtitle` a snapshot shown when the target is gone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub route: String,
    pub title: String,
    pub subtitle: String,
    pub added_at_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RadioStation {
    pub id: String,
    pub name: String,
    pub stream_url: String,
    pub genre: String,
    pub location: String,
    pub codec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserTag {
    pub id: String,
    pub name: String,
    pub color_hex: u32,
    pub track_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    Queue,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Queue,
            Self::Queue => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repeat off",
            Self::Queue => "Repeating queue",
            Self::One => "Repeating current track",
        }
    }
}

pub fn format_clock(seconds: f64) -> String {
    let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    let total = safe.floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}
