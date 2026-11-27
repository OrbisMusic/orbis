//! Domain types for federated open-licensed music search, preview, and 1-click downloads.

use orbis_types::Track;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Supported zero-key open-licensed online music catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OnlineSource {
    InternetArchive,
    Jamendo,
    Wikimedia,
}

impl OnlineSource {
    /// Human-readable short badge label for UI display.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::InternetArchive => "Internet Archive",
            Self::Jamendo => "Jamendo CC",
            Self::Wikimedia => "Wikimedia",
        }
    }
}

/// Audio container/codec tier surfaced on search hits and release tracks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioFormat {
    Flac24,
    Flac,
    Wav,
    Ogg,
    Mp3,
    Other(String),
}

impl AudioFormat {
    /// Returns `true` when the format is lossless PCM/FLAC.
    #[must_use]
    pub const fn is_lossless(&self) -> bool {
        matches!(self, Self::Flac24 | Self::Flac | Self::Wav)
    }

    /// Returns a concise uppercase badge label.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Flac24 => "24-BIT FLAC",
            Self::Flac => "FLAC",
            Self::Wav => "WAV",
            Self::Ogg => "OGG",
            Self::Mp3 => "MP3",
            Self::Other(s) => s.as_str(),
        }
    }

    /// Returns the preferred lowercase file extension for saving locally.
    #[must_use]
    pub fn extension(&self) -> &str {
        match self {
            Self::Flac24 | Self::Flac => "flac",
            Self::Wav => "wav",
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
            Self::Other(_) => "mp3",
        }
    }

    /// Fidelity priority rank used when choosing the best master inside a release.
    #[must_use]
    pub const fn quality_rank(&self) -> u8 {
        match self {
            Self::Flac24 => 5,
            Self::Flac => 4,
            Self::Wav => 3,
            Self::Ogg => 2,
            Self::Mp3 => 1,
            Self::Other(_) => 0,
        }
    }
}

impl fmt::Display for AudioFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Verified open license metadata attached to an online catalog item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineLicense {
    pub label: String,
    pub url: Option<String>,
    pub attribution: Option<String>,
}

/// Unified online catalog hit returned from federated search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OnlineItem {
    pub id: String,
    pub source: OnlineSource,
    pub is_release: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub duration_sec: Option<f64>,
    pub format: AudioFormat,
    pub file_size_bytes: Option<u64>,
    pub license: OnlineLicense,
    pub cover_url: Option<String>,
    pub download_url: Option<String>,
    pub preview_url: Option<String>,
    pub ia_identifier: Option<String>,
}

/// Single playable/downloadable track resolved from an Internet Archive release.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseTrack {
    pub id: String,
    pub track_num: Option<u16>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub duration_sec: Option<f64>,
    pub format: AudioFormat,
    pub preview_format: AudioFormat,
    pub file_size_bytes: Option<u64>,
    pub download_url: String,
    pub preview_url: String,
}

/// Filter options passed to [`crate::search_all`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchFilter {
    pub source: Option<OnlineSource>,
    pub lossless_only: bool,
}

/// Per-provider outcome returned alongside aggregated online hits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderStatus {
    Ok(usize),
    Skipped,
    Error(String),
}

/// Aggregated result from querying enabled online providers concurrently.
#[derive(Debug, Clone, Default)]
pub struct OnlineSearchResult {
    pub items: Vec<OnlineItem>,
    pub statuses: Vec<(OnlineSource, ProviderStatus)>,
}

/// Progress and terminal lifecycle events emitted by a 1-click download task.
#[derive(Debug, Clone)]
pub enum TransferEvent {
    Queued,
    Progress { done: u64, total: Option<u64> },
    Tagging,
    Completed { track: Box<Track> },
    Cancelled,
    Failed(String),
}

/// Formats a byte count into a concise human-readable string (e.g. `13.5 MB`, `1.2 GB`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
