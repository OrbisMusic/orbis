use crate::Track;
use crate::graph::{Credit, CurationState, LensCriteria};
use crate::signal::{DspConfig, VolumeMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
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
        policy: super::PlaybackPolicy,
    },
    EnqueueTrack {
        track_id: String,
    },
    /// Replaces the queue; nothing valid in `fill` leaves it alone (as `start_queue` does).
    ReplaceQueue {
        fill: super::QueueFill,
        autoplay: bool,
        #[serde(default)]
        start_sec: f64,
    },
    /// One queue-page edit, with today's rules (base sync, undo, reloading only when the current track changes).
    QueueEdit {
        edit: super::QueueEdit,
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
    /// Imports new or changed audio files from the library folders on one background scan of the core (a quarter of one
    /// core, batches saved as they are found and appended to the queue, like `IngestTracks`). Ids in `skip_ids` stay
    /// out; files the library knows and that are unchanged since `unchanged_since` (unix seconds) are not re-read.
    /// While a scan runs, sending it again collects what was imported since the last call (`OrbisResponse::Scanned`).
    ScanFolders {
        paths: Vec<String>,
        unchanged_since: u64,
        #[serde(default)]
        skip_ids: Vec<String>,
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
        policy: super::PlaybackPolicy,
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
        patches: Vec<super::TagPatch>,
        #[serde(default = "default_dry_run")]
        dry_run: bool,
    },
    PreviewTagPlan {
        target: crate::TagTarget,
        plan: crate::TagPlan,
    },
    StartTagJob {
        target: crate::TagTarget,
        plan: crate::TagPlan,
        label: String,
    },
    CancelTagJob {
        job_id: u64,
    },
    UndoTagTransaction {
        tx_id: String,
    },
    /// Devices are addressed by CoreAudio UID (`AudioTargetInfo::uid`), never by display name.
    SelectTarget {
        uid: String,
        exclusive: bool,
        resync_delay_ms: u16,
    },
    SwitchOutput {
        uid: String,
    },
    ListTargets,
    GetSnapshot,
    GetLedger,
    GetMeter,
    /// One UI write for the store's single writer; answered with `OrbisResponse::Stored`.
    Store(crate::StoreWrite),
    /// The extra tag separators (of `SEPARATOR_CHOICES`) the scanner and the writer split on besides `;`. A handle
    /// that holds this Mac's writer applies them itself, for this process.
    SetExtraSeparators {
        separators: Vec<String>,
    },
    /// The catalog was replaced (backup restore): rebuild the search index from it.
    ReindexSearch,
}

fn default_dry_run() -> bool {
    true
}

fn default_true() -> bool {
    true
}
