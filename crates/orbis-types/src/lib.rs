pub mod ai;
pub mod alpha;
pub mod artist_view;
pub mod au;
pub mod autoeq;
pub mod backup;
pub mod biquad;
pub mod catalog_keys;
pub mod classical_view;
pub mod control;
pub mod deck;
pub mod dop_consent;
pub mod enrich;
pub mod graph;
pub mod head_model;
pub mod headphone_catalog;
pub mod headspace;
pub mod home_view;
pub mod library_query;
pub mod local_work;
pub mod lyrics;
pub mod metadata;
pub mod paths;
pub mod queries;
pub mod queue_rules;
mod session;
pub mod signal;
pub mod speaker;
pub mod spectro_verdict;
pub mod spectrogram;
pub mod store_write;
pub mod tag_actions;
pub mod tag_inspector;
pub mod track_ids;
pub mod user_profile;
pub mod user_reads;
pub mod version;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use ai::{AiApiProvider, AiCliKind, AiCliModelPref, AiEngineConfig, AiEngineMode};
pub use lyrics::{LyricLine, LyricWord, ParsedLyrics, parse_lrc};
pub use metadata::{
    ALBUM_FACT_FIELDS, AlbumMetadata, ArtistEra, ArtistMetadata, MatchConfidence, MetadataCredit, OnlineTrackInfo, PinnedRelease, TagFacts, TrackMetadata,
    is_mbid, is_verified_source,
};

pub use au::{AuChainConfig, AuPluginId, AuPluginInfo, AuSlotConfig, AuSlotStatus, MAX_AU_SLOTS};
pub use autoeq::parse_autoeq_parametric;
pub use backup::{BackupConfig, BackupLocation, BackupManifest, BackupSchedule, BackupScope, BackupVersionEntry, UserDataSnapshot, default_backup_dir};
pub use biquad::{BiquadCoeffs, magnitude_response_curve};
pub use control::{
    AudioTargetInfo, CoreEvent, CoreSnapshot, DeviceAudioProfile, GearProfile, MeterTapSnapshot, OrbisCommand, OrbisResponse, PairedDevice, PlaybackPolicy,
    QueueEdit, QueueFill, TagDiff, TagPatch,
};
pub use deck::{ColorMode, DeckThemeId, LayoutSlots, LocaleId};
pub use graph::{
    AlbumEdition, AlbumGraphDetails, Credit, CreditRole, CurationState, FacetBucket, LensBookmark, LensCriteria, LensResult, Movement, SearchHit,
    SearchHitKind, TrackAnalysis, TrackStat, Work, parse_key_token,
};
pub use head_model::HeadModel;
pub use headphone_catalog::{HeadphoneForm, HeadphonePreset, builtin_headphone_catalog};
pub use headspace::{DitherBits, DitherConfig, HeadSpaceConfig, NoiseShaping};
pub use paths::{OrbisPaths, app_support_dir, default_db_path, resolve_home_dir, resolve_home_dir_with};
pub use queries::{ClassicalGraphIndex, GenreAlbum, GenreFacts, LibraryFacets, QueryHandle, QueryRequest, Reply};
pub use session::{COUNTED_PLAY_PCT, PersistedSession, SEPARATOR_CHOICES, default_music_dir};
pub use signal::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, LoudnessNormMode, MAX_PEQ_BANDS, PeqBand, PeqFilterKind, StreamMode, UpsampleMode, VolumeMode,
};
pub use speaker::{DsdModulatorMode, SpeakerSetupConfig};
pub use store_write::StoreWrite;
pub use tag_actions::{ActionGroup, AutoNumberPlan, CaseMode, DEFAULT_TEXT_FIELDS, FilenameToTagPlan, TagAction, builtin_action_groups, extract_pattern_vars};
pub use tag_inspector::{
    AggregatedValue, CoverEdit, CoverSummary, DEEP_INSPECT_CAP, FieldEdit, FileSample, InspectTagsRequest, MAX_COVER_IMAGE_BYTES, MAX_EXPLICIT_TAG_IDS,
    MAX_SAMPLE_FILES, PREVIEW_DIFF_CAP, PREVIEW_SCAN_CAP, TagFieldId, TagFormPatch, TagInspectionSummary, TagJobResultSummary, TagPlan, TagPlanPreviewResult,
    TagTarget, TagUndoSummary,
};
pub use track_ids::{fnv1a, track_id_for_path};
pub use user_profile::{AVATAR_PRESET_COUNT, AvatarKind, DEFAULT_PROFILE_ID, UserProfile};
pub use version::{APP_VERSION, CHANGELOG_MD, ChangelogEntry, is_newer_version, parse_changelog_entries, parse_latest_version_from_changelog};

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

    /// (disc, track) the file name starts with: "03 - Title.wav", "7. Title", "12_Title", or Apple Music's
    /// multi-disc "1-03 Title" (disc 1, track 3). That is the order of the user's own edition. A bare leading
    /// number needs a zero ("07 Title") so "7 Years" is not read as track 7.
    pub fn file_position(&self) -> Option<(Option<u16>, u16)> {
        let lead = |s: &str| s.chars().take_while(char::is_ascii_digit).count();
        let stem = self.audio_path.file_stem()?.to_str()?.trim_start();
        let digits = lead(stem);
        if !(1..=3).contains(&digits) {
            return None;
        }
        let first: u16 = stem[..digits].parse().ok()?;
        if let Some(after) = stem[digits..].strip_prefix('-') {
            let d2 = lead(after);
            if (1..=3).contains(&d2) && after[d2..].starts_with(' ') {
                return after[..d2].parse().ok().filter(|&n| n > 0).map(|n| (Some(first), n));
            }
        }
        let rest = stem[digits..].trim_start();
        let separated = rest.starts_with(['-', '.', '_', ')']) || (stem.starts_with('0') && digits > 1 && !rest.is_empty());
        (separated && first > 0).then_some((None, first))
    }

    /// First of a multi-value genre ("Jazz; Bossa Nova" -> "Jazz").
    pub fn primary_genre(&self) -> &str {
        self.genre.split(';').next().unwrap_or("").trim()
    }

    /// Album identity. Tracks without a real album get a key of their own, so they never cluster together.
    pub fn cluster_key(&self) -> String {
        let norm = |s: &str| {
            // "(What's the Story) Morning Glory?" has nothing before the bracket: keep the whole title.
            let base = s.split(['(', '[']).next().filter(|b| b.chars().any(char::is_alphanumeric)).unwrap_or(s);
            base.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>()
        };
        if !self.has_album() {
            return format!("{}::#{}", norm(&self.artist), self.id);
        }
        format!("{}::{}", norm(&self.artist), norm(&self.album))
    }
}

mod collections;
#[cfg(test)]
mod tests;

pub use collections::{Condition, Mix, Playlist, Rule, RuleField, RuleGroup, RuleOp, SmartRules, SmartSort};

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
