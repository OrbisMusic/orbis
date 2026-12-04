mod commands;
mod events;
#[cfg(test)]
mod tests;

pub use commands::OrbisCommand;
pub use events::{CoreEvent, CoreSnapshot, OrbisResponse};

use crate::signal::{DspConfig, VolumeMode};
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
    /// CoreAudio `kAudioDevicePropertyDeviceUID`: the key for profiles and DoP consent (names can repeat). Empty when unknown.
    pub uid: String,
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
            uid: String::new(),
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
    pub resync_delay_ms: u16,
    pub dsp: DspConfig,
    pub loudness_target_lufs: Option<f32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum PlaybackPolicy {
    #[default]
    #[serde(alias = "enqueue_next")]
    EnqueueNext,
    #[serde(alias = "interrupt_current")]
    InterruptCurrent,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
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
    /// CoreAudio device UID; profiles are never keyed by display name.
    pub device_uid: String,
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
    /// The tracks of the artists the grid lists, artist by artist in the grid's order, each artist in library order.
    Artists {
        query: crate::artist_view::ArtistQuery,
        /// A shuffle anchors on the first track (Play with shuffle on) instead of the seed's pick (Shuffle all).
        from_start: bool,
        shuffle_seed: Option<u64>,
    },
    /// The tracks of the composers the grid lists, composer by composer in the grid's order, each in library order.
    Composers {
        query: crate::classical_view::ClassicalQuery,
        /// Only this composer (a card's play button).
        key: Option<String>,
        /// A shuffle anchors on the first track (Play with shuffle on) instead of the seed's pick (Shuffle all).
        from_start: bool,
        shuffle_seed: Option<u64>,
    },
    /// One recording of each work the list shows, movements together and in order, works in the list's order.
    Compositions {
        query: crate::classical_view::ClassicalQuery,
        /// Work key -> the recording key pinned as its reference; a work without a (valid) pin plays its first recording.
        pinned: std::collections::BTreeMap<String, String>,
        /// Shuffles the works, never their movements.
        work_shuffle: Option<u64>,
        /// Only this work (a row's play button).
        only: Option<String>,
        /// With a track shuffle on, the chosen recording's movements are shuffled (anchored on the first).
        shuffle_seed: Option<u64>,
    },
    /// The tracks of the albums the grid lists, album by album in the grid's order, each album in library order.
    Albums {
        query: crate::library_query::AlbumQuery,
        /// A shuffle anchors on the first track (Play with shuffle on) instead of the seed's pick (Shuffle all).
        from_start: bool,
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
    /// The tracks answering `query`, in its order (a page's "add all to queue" without holding the list).
    AppendQuery {
        query: crate::library_query::LibraryQuery,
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
