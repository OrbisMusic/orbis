pub mod ai;
pub mod au;
pub mod catalog_keys;
pub mod control;
pub mod deck;
pub mod dop_consent;
pub mod graph;
pub mod headspace;
pub mod library_query;
pub mod lyrics;
pub mod metadata;
pub mod queue_rules;
pub mod signal;
pub mod speaker;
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
pub use control::{
    AudioTargetInfo, CoreEvent, CoreSnapshot, DeviceAudioProfile, GearProfile, MeterTapSnapshot, OrbisCommand, OrbisResponse, PairedDevice, PlaybackPolicy,
    QueueEdit, QueueFill, TagDiff, TagPatch,
};
pub use deck::{ColorMode, DeckThemeId, LayoutSlots, LocaleId};
pub use graph::{
    AlbumEdition, AlbumGraphDetails, Credit, CreditRole, CurationState, FacetBucket, LensBookmark, LensCriteria, LensResult, Movement, SearchHit,
    SearchHitKind, TrackAnalysis, TrackStat, Work, parse_key_token,
};
pub use headspace::{DitherBits, DitherConfig, HeadSpaceConfig, NoiseShaping};
pub use signal::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, LoudnessNormMode, MAX_PEQ_BANDS, PeqBand, PeqFilterKind, StreamMode, UpsampleMode, VolumeMode,
};
pub use speaker::{DsdModulatorMode, SpeakerSetupConfig};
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mix {
    /// Stable id ("favorites", "genre:Jazz", …) so saves and the playing mix survive a daily rebuild.
    #[serde(default)]
    pub key: String,
    /// Index of the bundled `mixes/mix-N.jpg` backdrop, used when `cover_path` is `None`.
    #[serde(default)]
    pub art: u8,
    pub first: String,
    pub last: String,
    /// The line under the description: the mix's lead artists.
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
    /// Set for a smart playlist: `songs` is then re-derived from these rules, never edited by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<SmartRules>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SmartRules {
    /// Index into the UI's swatch / icon lists.
    pub color: u8,
    pub icon: u8,
    pub root: RuleGroup,
    pub limit: Option<u32>,
    pub sort: SmartSort,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct RuleGroup {
    /// Any rule may match (otherwise all must).
    pub any: bool,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Rule {
    Cond(Condition),
    Group(RuleGroup),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Condition {
    pub field: RuleField,
    pub op: RuleOp,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleField {
    Title,
    Artist,
    Album,
    Genre,
    Format,
    Rating,
    Plays,
    LastPlayed,
    Added,
    Year,
    SampleRate,
    BitDepth,
    Duration,
    Liked,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleOp {
    Contains,
    NotContains,
    Is,
    IsNot,
    AtLeast,
    AtMost,
    InLast,
    NotInLast,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum SmartSort {
    #[default]
    Natural,
    Title,
    Artist,
    Album,
    Rating,
    MostPlayed,
    LastPlayed,
    Added,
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

#[cfg(test)]
mod file_number_tests {
    use super::Track;

    #[test]
    fn reads_the_number_a_file_name_starts_with() {
        let n = |name: &str| {
            Track {
                id: String::new(),
                title: String::new(),
                album: String::new(),
                artist: String::new(),
                genre: String::new(),
                duration: 1.0,
                sample_rate: 44_100,
                bit_depth: 16,
                format: "FLAC".into(),
                is_lossy: false,
                is_dsd: false,
                wave: vec![],
                cover_path: None,
                audio_path: name.into(),
            }
            .file_position()
        };
        assert_eq!(n("/a/03 - Tim Em La Cua Anh.wav"), Some((None, 3)));
        assert_eq!(n("/a/7. Title.flac"), Some((None, 7)));
        assert_eq!(n("/a/12_Title.flac"), Some((None, 12)));
        assert_eq!(n("/a/07 Title.flac"), Some((None, 7)));
        assert_eq!(n("/a/1-03 Title.m4a"), Some((Some(1), 3)), "Apple Music multi-disc name");
        assert_eq!(n("/a/2-01 Title.m4a"), Some((Some(2), 1)));
        assert_eq!(n("/a/03-Title.flac"), Some((None, 3)));
        assert_eq!(n("/a/7 Years.flac"), None, "a bare number without zero is part of the title");
        assert_eq!(n("/a/1999 - Remaster.flac"), None, "a year is not a track number");
        assert_eq!(n("/a/Title.flac"), None);
    }
}
