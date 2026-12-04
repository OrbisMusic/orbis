use crate::TagDiff;
use crate::tag_inspector::TagFieldId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::TagTarget;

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
#[serde(default)]
pub struct TagInspectionSummary {
    pub track_count: u64,
    pub writable_count: u64,
    pub readonly_reasons: Vec<(String, u64)>,
    pub sampled_files: Option<(usize, u64)>,
    pub fields: BTreeMap<TagFieldId, AggregatedValue>,
    pub extended: BTreeMap<String, AggregatedValue>,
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
