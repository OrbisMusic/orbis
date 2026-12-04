use super::{AudioTargetInfo, MeterTapSnapshot, TagDiff};
use crate::Track;
use crate::graph::{AlbumEdition, AlbumGraphDetails, FacetBucket, LensBookmark, LensResult, SearchHit};
use crate::signal::{DspConfig, FidelityLedger, VolumeMode};
use serde::{Deserialize, Serialize};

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
    /// In the answer to an enqueue: ids left out because they have no catalog row (or are not in the library). 0 elsewhere.
    #[serde(default)]
    pub rejected: u32,
}

/// Wire shape: `{"status": "<variant>", "data": <payload>}` (adjacently tagged; internal tagging cannot carry the `Vec` variants).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // short-lived channel message; boxing would churn every caller and the serde shape
pub enum OrbisResponse {
    Ok {
        message: String,
    },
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
    TagPreview {
        applied: bool,
        diffs: Vec<TagDiff>,
    },
    TagPlanPreview(crate::TagPlanPreviewResult),
    TagJobStarted {
        job_id: u64,
    },
    AuPlugins(Vec<crate::AuPluginInfo>),
    AuChain {
        chain: crate::AuChainConfig,
        slots: Vec<crate::AuSlotStatus>,
    },
    QueueWindow {
        start: u64,
        ids: Vec<String>,
    },
    Stored {
        changed: bool,
    },
    /// Tracks a scan imported since the last `ScanFolders`; `done` once it ended, `saved` false when a batch failed to save.
    Scanned {
        tracks: Vec<Track>,
        done: bool,
        saved: bool,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // short-lived channel message; boxing would churn every caller and the serde shape
pub enum CoreEvent {
    StateChanged(CoreSnapshot),
    LedgerUpdated(FidelityLedger),
    MeterUpdated(MeterTapSnapshot),
    DeckChanged {
        deck_id: String,
    },
    LibraryUpdated {
        track_count: usize,
    },
    TrackEnded,
    PreviewEnded,
    LoadFailed {
        message: String,
    },
    Toast {
        message: String,
    },
    ReadFailed {
        name: String,
        error: String,
    },
    TagJobProgress {
        job_id: u64,
        done: u64,
        total: u64,
        failed: u64,
    },
    TagJobFinished {
        job_id: u64,
        tx_id: Option<String>,
        applied: u64,
        failed: u64,
        failures_sample: Vec<String>,
        touched_cover_paths: Vec<std::path::PathBuf>,
        renames: crate::catalog_keys::Renames,
    },
}

impl CoreEvent {
    /// `ReadFailed`: the playing track could not be read to its end (a dropped NAS, an unplugged disk) and still ends
    /// as usual; it names the file only, not its folder.
    pub fn read_failed(path: &std::path::Path, error: String) -> Self {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        Self::ReadFailed { name, error }
    }
}

#[cfg(test)]
mod tests {
    use super::CoreEvent;
    use std::path::Path;

    #[test]
    fn a_read_failure_names_the_file_without_its_folder() {
        let ev = CoreEvent::read_failed(Path::new("/Volumes/NAS/Jazz/01 Take Five.flac"), "Broken pipe".into());
        assert_eq!(ev, CoreEvent::ReadFailed { name: "01 Take Five.flac".into(), error: "Broken pipe".into() });
    }
}
