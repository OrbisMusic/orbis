use crate::Track;
use crate::graph::{AlbumEdition, AlbumGraphDetails, Credit, CurationState, FacetBucket, LensBookmark, LensCriteria, LensResult, SearchHit};
use crate::signal::{DspConfig, FidelityLedger, VolumeMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeterTapSnapshot {
    pub rms_db: [f32; 2],
    pub peak_db: [f32; 2],
    pub peak_linear: [f32; 2],
    pub spectrum_64: Vec<u8>,
}

impl Default for MeterTapSnapshot {
    fn default() -> Self {
        Self { rms_db: [-96.0, -96.0], peak_db: [-96.0, -96.0], peak_linear: [0.0, 0.0], spectrum_64: vec![0; 64] }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioTargetInfo {
    pub id: String,
    pub name: String,
    pub nominal_rate: u32,
    pub supported_rates: Vec<u32>,
    pub exclusive_hog: bool,
    pub integer_mode: bool,
    pub dop_capable: bool,
    pub resync_delay_ms: u16,
}

impl Default for AudioTargetInfo {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Mac System Audio".into(),
            nominal_rate: 48_000,
            supported_rates: vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000],
            exclusive_hog: false,
            integer_mode: false,
            dop_capable: false,
            resync_delay_ms: 50,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GearProfile {
    pub id: String,
    pub name: String,
    pub output_device: Option<String>,
    pub resync_delay_ms: u16,
    pub dsp: DspConfig,
    pub loudness_target_lufs: Option<f32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum PlaybackPolicy {
    #[default]
    EnqueueNext,
    InterruptCurrent,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagPatch {
    pub track_id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagDiff {
    pub track_id: String,
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub created_at: u64,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceAudioProfile {
    pub device_name: String,
    pub exclusive_hog: bool,
    pub resync_delay_ms: u16,
    pub volume_mode: VolumeMode,
    #[serde(default)]
    pub dsp: Option<DspConfig>,
    /// Last volume (0–100) used on this device; `None` for profiles saved before it was tracked.
    #[serde(default)]
    pub volume: Option<u8>,
}

/// What a new queue is made of: explicit ids, or a page's query materialised (and frozen) when Play is pressed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QueueFill {
    /// `pos` plays first; with a shuffle seed it is the anchor that leads the shuffled order.
    Ids {
        ids: Vec<String>,
        pos: u64,
        shuffle_seed: Option<u64>,
    },
    Query {
        query: crate::library_query::LibraryQuery,
        start_id: Option<String>,
        shuffle_seed: Option<u64>,
    },
}

/// The queue page's edits (positions are queue rows, history included).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum QueueEdit {
    Append {
        ids: Vec<String>,
    },
    InsertNext {
        id: String,
    },
    Move {
        from: u64,
        to: u64,
    },
    CopyOrMoveNext {
        idx: u64,
    },
    Remove {
        positions: Vec<u64>,
    },
    /// `count` Orbit Radio picks seeded by the current track (unqueued tracks first), appended; an empty queue starts playing them.
    AppendRadio {
        count: u64,
    },
    /// Tracks that left the library, wherever they are queued.
    RemoveIds {
        ids: Vec<String>,
    },
    ClearUpcoming,
    ClearHistory,
    ClearAll,
    Dedupe,
    Undo,
    Reshuffle {
        seed: u64,
    },
    Unshuffle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum OrbisCommand {
    Play,
    Pause,
    TogglePlay,
    Next,
    Prev,
    Seek {
        seconds: f64,
    },
    SetVolume {
        volume: u8,
    },
    /// AI/MCP-originated volume: raises at most +10 over the current volume and never unmutes.
    AiSetVolume {
        volume: u8,
    },
    SetVolumeMode {
        mode: VolumeMode,
    },
    SetMute {
        muted: bool,
    },
    PlayTrack {
        track_id: String,
        #[serde(default)]
        policy: PlaybackPolicy,
    },
    EnqueueTrack {
        track_id: String,
    },
    /// Replaces the queue; nothing valid in `fill` leaves it alone (as `start_queue` does).
    ReplaceQueue {
        fill: QueueFill,
        autoplay: bool,
        #[serde(default)]
        start_sec: f64,
    },
    /// One queue-page edit, with today's rules (base sync, undo, reloading only when the current track changes).
    QueueEdit {
        edit: QueueEdit,
    },
    /// Writes the queue now (app quit); answers once it is on disk.
    FlushQueue,
    /// Plays the row at `slot` from its start.
    QueueJump {
        slot: u64,
        autoplay: bool,
    },
    /// Every id from `start` to the end in one answer (`QueueWindow`): saving the queue as a playlist.
    QueueIdsFrom {
        start: u64,
    },
    /// Up to 500 ids from `start`; answered with `OrbisResponse::QueueWindow`.
    QueueWindow {
        start: u64,
        limit: u64,
    },
    IngestTracks {
        tracks: Vec<Track>,
        #[serde(default = "default_true")]
        append_to_queue: bool,
    },
    /// Drops tracks from the library DB and search index; files on disk are left alone.
    RemoveTracks {
        track_ids: Vec<String>,
    },
    /// Replaces the set of library folders the core watches for file changes.
    WatchFolders {
        paths: Vec<String>,
    },
    PreviewFile {
        path: String,
    },
    StopPreview,
    StartOrbitRadio {
        seed_track_id: String,
        #[serde(default)]
        limit: usize,
        #[serde(default)]
        policy: PlaybackPolicy,
    },
    ApplyDsp {
        config: DspConfig,
    },
    LoadIr {
        path: Option<String>,
    },
    /// Installed Audio Unit effects (`aufx` / `aumf`).
    ListAuPlugins,
    /// Replace the Audio Unit chain; instances whose `slot_id` survives stay live.
    SetAuChain {
        chain: crate::AuChainConfig,
    },
    /// The chain and slot status; `status_only` skips serialising every plugin's parameters.
    CaptureAuChain {
        #[serde(default)]
        status_only: bool,
    },
    /// Open the plugin's editor window on the host Mac.
    OpenAuEditor {
        slot_id: u64,
    },
    ApplyGearProfile {
        profile_id: String,
    },
    SwitchEdition {
        cluster_key: String,
        edition_label: String,
    },
    ListEditions {
        cluster_key: Option<String>,
    },
    GetAlbumGraph {
        track_ids: Vec<String>,
    },
    SaveTrackCredits {
        credits: Vec<Credit>,
    },
    SetCuration {
        track_id: String,
        state: CurationState,
    },
    QueryLens {
        criteria: LensCriteria,
    },
    SaveLensBookmark {
        name: String,
        criteria: LensCriteria,
    },
    DeleteLensBookmark {
        id: String,
    },
    ListLensBookmarks,
    SetTrackTag {
        track_id: String,
        tag: String,
        attached: bool,
    },
    ListTrackTags {
        track_id: String,
    },
    ListUserTags,
    Search {
        query: String,
        #[serde(default)]
        limit: usize,
    },
    /// Library tracks by id, in the order asked; unknown ids are skipped (phone "Up next" list).
    GetTracks {
        track_ids: Vec<String>,
    },
    SwitchDeck {
        deck_id: String,
    },
    ListDecks,
    ResetDeckSafe,
    ApplyGeneratedDeck {
        slug: String,
        layout_json: String,
        theme_json: Option<String>,
        widget_js: Option<String>,
    },
    StageTagEdits {
        patches: Vec<TagPatch>,
        #[serde(default = "default_dry_run")]
        dry_run: bool,
    },
    SelectTarget {
        name: String,
        exclusive: bool,
        resync_delay_ms: u16,
    },
    SwitchOutput {
        name: String,
    },
    ListTargets,
    GetSnapshot,
    GetLedger,
    GetMeter,
}

fn default_dry_run() -> bool {
    true
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoreSnapshot {
    pub playing: bool,
    #[serde(default)]
    pub preview_active: bool,
    pub elapsed: f64,
    pub volume: u8,
    pub volume_mode: VolumeMode,
    pub muted: bool,
    pub current_track: Option<Track>,
    pub slot: usize,
    pub active_deck: String,
    pub dsp: DspConfig,
    pub ledger: Option<FidelityLedger>,
    pub target: AudioTargetInfo,
    /// 2 = the core owns the queue and the fields below are set; older cores send none of them.
    #[serde(default)]
    pub protocol: u32,
    #[serde(default)]
    pub queue_len: u64,
    /// Moves on every queue edit.
    #[serde(default)]
    pub queue_rev: u64,
    /// Up to 50 ids after `slot`.
    #[serde(default)]
    pub upcoming: Vec<String>,
    /// Seconds of the tracks after `slot`.
    #[serde(default)]
    pub remaining_secs: f64,
    /// The last queue-page edit can be undone (one level, kept by the core).
    #[serde(default)]
    pub queue_can_undo: bool,
}

/// Wire shape: `{"status": "<variant>", "data": <payload>}` (adjacently tagged; internal tagging cannot carry the `Vec` variants).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // short-lived channel message; boxing would churn every caller and the serde shape
pub enum OrbisResponse {
    Ok { message: String },
    Snapshot(CoreSnapshot),
    Ledger(FidelityLedger),
    Meter(MeterTapSnapshot),
    Lens(LensResult),
    Search(Vec<SearchHit>),
    Tracks(Vec<Track>),
    Editions(Vec<AlbumEdition>),
    AlbumGraph(AlbumGraphDetails),
    Decks(Vec<String>),
    Targets(Vec<AudioTargetInfo>),
    Bookmarks(Vec<LensBookmark>),
    Tags(Vec<FacetBucket>),
    TrackTags(Vec<String>),
    TagPreview { applied: bool, diffs: Vec<TagDiff> },
    AuPlugins(Vec<crate::AuPluginInfo>),
    AuChain { chain: crate::AuChainConfig, slots: Vec<crate::AuSlotStatus> },
    QueueWindow { start: u64, ids: Vec<String> },
    Error { code: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // short-lived channel message; boxing would churn every caller and the serde shape
pub enum CoreEvent {
    StateChanged(CoreSnapshot),
    LedgerUpdated(FidelityLedger),
    MeterUpdated(MeterTapSnapshot),
    DeckChanged { deck_id: String },
    LibraryUpdated { track_count: usize },
    TrackEnded,
    PreviewEnded,
    LoadFailed { message: String },
    Toast { message: String },
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn every_response_variant_round_trips_through_json() {
        let ledger = FidelityLedger { stages: Vec::new(), compute_headroom_x: 1.0, clipped_samples: 0 };
        let all = vec![
            OrbisResponse::Ok { message: "ok".into() },
            OrbisResponse::Snapshot(CoreSnapshot {
                playing: true,
                preview_active: false,
                elapsed: 1.5,
                volume: 40,
                volume_mode: VolumeMode::Dsp64Bit,
                muted: false,
                current_track: None,
                slot: 0,
                active_deck: "d".into(),
                dsp: DspConfig::default(),
                ledger: Some(ledger.clone()),
                target: AudioTargetInfo::default(),
                protocol: 2,
                queue_len: 1,
                queue_rev: 3,
                upcoming: Vec::new(),
                remaining_secs: 0.0,
                queue_can_undo: false,
            }),
            OrbisResponse::Ledger(ledger),
            OrbisResponse::Meter(MeterTapSnapshot::default()),
            OrbisResponse::Lens(LensResult::default()),
            OrbisResponse::Search(Vec::new()),
            OrbisResponse::Editions(Vec::new()),
            OrbisResponse::AlbumGraph(AlbumGraphDetails::default()),
            OrbisResponse::Decks(vec!["studio".into()]),
            OrbisResponse::Targets(vec![AudioTargetInfo::default()]),
            OrbisResponse::Bookmarks(Vec::new()),
            OrbisResponse::Tags(vec![FacetBucket { label: "jazz".into(), count: 2 }]),
            OrbisResponse::TrackTags(vec!["x".into()]),
            OrbisResponse::TagPreview { applied: false, diffs: Vec::new() },
            OrbisResponse::AuPlugins(Vec::new()),
            OrbisResponse::AuChain { chain: Default::default(), slots: Vec::new() },
            OrbisResponse::Error { code: "c".into(), message: "m".into() },
        ];
        for resp in all {
            let json = serde_json::to_string(&resp).unwrap_or_else(|e| panic!("serialize {resp:?}: {e}"));
            let back: OrbisResponse = serde_json::from_str(&json).unwrap_or_else(|e| panic!("deserialize {json}: {e}"));
            assert_eq!(back, resp);
        }
    }
}
