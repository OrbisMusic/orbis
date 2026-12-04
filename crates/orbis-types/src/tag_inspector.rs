use crate::TagDiff;
use crate::library_query::LibraryQuery;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const DEEP_INSPECT_CAP: usize = 200;
pub const PREVIEW_DIFF_CAP: usize = 100;
pub const PREVIEW_SCAN_CAP: usize = 500;
pub const MAX_EXPLICIT_TAG_IDS: usize = 10_000;
pub const MAX_SAMPLE_FILES: usize = 50;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum TagFieldId {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Year,
    TrackNumber,
    TrackTotal,
    DiscNumber,
    DiscTotal,
    Comment,
    Lyrics,
    Composer,
    Conductor,
    Work,
    Movement,
    MovementNumber,
    Label,
    CatalogNumber,
    Producer,
    Engineer,
    Mastering,
    Soloist,
    Orchestra,
    Isrc,
    Barcode,
}

impl TagFieldId {
    pub const ALL: [Self; 26] = [
        Self::Title,
        Self::Artist,
        Self::AlbumArtist,
        Self::Album,
        Self::Genre,
        Self::Year,
        Self::TrackNumber,
        Self::TrackTotal,
        Self::DiscNumber,
        Self::DiscTotal,
        Self::Comment,
        Self::Lyrics,
        Self::Composer,
        Self::Conductor,
        Self::Work,
        Self::Movement,
        Self::MovementNumber,
        Self::Label,
        Self::CatalogNumber,
        Self::Producer,
        Self::Engineer,
        Self::Mastering,
        Self::Soloist,
        Self::Orchestra,
        Self::Isrc,
        Self::Barcode,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::AlbumArtist => "album_artist",
            Self::Album => "album",
            Self::Genre => "genre",
            Self::Year => "year",
            Self::TrackNumber => "track_number",
            Self::TrackTotal => "track_total",
            Self::DiscNumber => "disc_number",
            Self::DiscTotal => "disc_total",
            Self::Comment => "comment",
            Self::Lyrics => "lyrics",
            Self::Composer => "composer",
            Self::Conductor => "conductor",
            Self::Work => "work",
            Self::Movement => "movement",
            Self::MovementNumber => "movement_number",
            Self::Label => "label",
            Self::CatalogNumber => "catalog_number",
            Self::Producer => "producer",
            Self::Engineer => "engineer",
            Self::Mastering => "mastering",
            Self::Soloist => "soloist",
            Self::Orchestra => "orchestra",
            Self::Isrc => "isrc",
            Self::Barcode => "barcode",
        }
    }

    pub const fn is_classical_or_credit(self) -> bool {
        matches!(
            self,
            Self::Composer
                | Self::Conductor
                | Self::Work
                | Self::Movement
                | Self::MovementNumber
                | Self::Label
                | Self::CatalogNumber
                | Self::Producer
                | Self::Engineer
                | Self::Mastering
                | Self::Soloist
                | Self::Orchestra
                | Self::Isrc
                | Self::Barcode
        )
    }

    pub fn from_key(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TagTarget {
    TrackIds { ids: Vec<String> },
    Album { cluster_key: String },
    Artist { artist_key: String },
    Query { query: LibraryQuery, excluded: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "op", content = "val", rename_all = "snake_case")]
pub enum FieldEdit<T> {
    #[default]
    Keep,
    Set(T),
    Clear,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct TagFormPatch {
    pub fields: BTreeMap<TagFieldId, FieldEdit<String>>,
}

impl TagFormPatch {
    pub fn set(&mut self, field: TagFieldId, val: impl Into<String>) {
        self.fields.insert(field, FieldEdit::Set(val.into()));
    }

    pub fn clear(&mut self, field: TagFieldId) {
        self.fields.insert(field, FieldEdit::Clear);
    }

    pub fn keep(&mut self, field: TagFieldId) {
        self.fields.remove(&field);
    }

    pub fn is_empty(&self) -> bool {
        self.fields.values().all(|v| matches!(v, FieldEdit::Keep))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "plan", rename_all = "snake_case")]
pub enum TagPlan {
    Form(TagFormPatch),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AggregatedValue {
    #[default]
    Empty,
    Same(String),
    Mixed {
        distinct: usize,
    },
}

impl AggregatedValue {
    pub fn merge(&mut self, val: &str, seen_distinct: &mut usize) {
        let trimmed = val.trim();
        match self {
            Self::Empty if trimmed.is_empty() => {}
            Self::Empty => {
                *self = Self::Same(trimmed.to_string());
                *seen_distinct = 1;
            }
            Self::Same(existing) if existing == trimmed => {}
            Self::Same(_) => {
                *seen_distinct = (*seen_distinct).max(1) + 1;
                *self = Self::Mixed { distinct: *seen_distinct };
            }
            Self::Mixed { distinct } => *distinct = (*distinct).max(2),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CoverSummary {
    #[default]
    None,
    Same {
        width: u32,
        height: u32,
        byte_len: usize,
        mime: String,
        folder_fallback: bool,
    },
    Mixed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileSample {
    pub track_id: String,
    pub filename: String,
    pub parent_dir: String,
    pub fields: BTreeMap<TagFieldId, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TagInspectionSummary {
    pub track_count: u64,
    pub writable_count: u64,
    pub readonly_reasons: Vec<(String, u64)>,
    pub sampled_files: Option<(usize, u64)>,
    pub fields: BTreeMap<TagFieldId, AggregatedValue>,
    pub cover: CoverSummary,
    pub sample_files: Vec<FileSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TagPlanPreviewResult {
    pub diffs: Vec<TagDiff>,
    pub affected_tracks: u64,
    pub truncated: bool,
    pub readonly_skipped: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagUndoSummary {
    pub tx_id: String,
    pub label: String,
    pub track_count: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct InspectTagsRequest {
    pub target: TagTarget,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TagJobResultSummary {
    pub job_id: u64,
    pub tx_id: Option<String>,
    pub applied: u64,
    pub failed: u64,
    pub failures_sample: Vec<String>,
    pub touched_cover_paths: Vec<PathBuf>,
}
