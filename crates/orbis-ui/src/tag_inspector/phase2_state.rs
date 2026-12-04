use gpui::RenderImage;
use orbis_mcp::metadata_online::{OnlineRelease, ReleaseCandidate};
use orbis_types::{AggregatedValue, CoverEdit, FieldEdit, TagFieldId};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    #[default]
    Tags,
    Extended,
    Artwork,
    Tools,
    Online,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldBufState {
    Unmodified(AggregatedValue),
    Edited(String),
    Cleared,
}

impl FieldBufState {
    pub fn display_value(&self) -> &str {
        match self {
            Self::Unmodified(AggregatedValue::Same(s)) | Self::Edited(s) => s.as_str(),
            Self::Unmodified(_) | Self::Cleared => "",
        }
    }

    pub fn is_dirty(&self) -> bool {
        !matches!(self, Self::Unmodified(_))
    }
}

pub(super) fn promote_buf<K: Ord>(map: &mut BTreeMap<K, FieldBufState>, key: K) -> Option<&mut String> {
    let entry = map.entry(key).or_insert(FieldBufState::Unmodified(AggregatedValue::Empty));
    let seed = match entry {
        FieldBufState::Edited(_) => String::new(),
        FieldBufState::Unmodified(AggregatedValue::Same(s)) => s.clone(),
        FieldBufState::Unmodified(_) | FieldBufState::Cleared => String::new(),
    };
    if !matches!(entry, FieldBufState::Edited(_)) {
        *entry = FieldBufState::Edited(seed);
    }
    match entry {
        FieldBufState::Edited(s) => Some(s),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveJobScope {
    CoreFields,
    ExtendedFields,
    CoverOnly,
    CoreAndCover,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorFocus {
    Core(TagFieldId),
    Ext(String),
    NewExtKey,
    NewExtVal,
    OnlineArtist,
    OnlineAlbum,
    OnlineBarcode,
    ToolPattern,
    ToolReplaceFrom,
    ToolReplaceTo,
    ToolSeqStart,
}

#[derive(Debug, Default)]
pub struct ExtendedState {
    pub edits: BTreeMap<String, FieldBufState>,
    pub new_key: String,
    pub new_val: String,
}

impl ExtendedState {
    pub fn apply_summary(&mut self, ext: &BTreeMap<String, AggregatedValue>) {
        self.edits.retain(|_, v| v.is_dirty());
        for (k, agg) in ext {
            self.edits.entry(k.clone()).or_insert_with(|| FieldBufState::Unmodified(agg.clone()));
        }
    }

    pub fn has_dirty(&self) -> bool {
        self.edits.values().any(FieldBufState::is_dirty)
    }

    pub fn build_plan(&self) -> Option<BTreeMap<String, FieldEdit<String>>> {
        let mut out = BTreeMap::new();
        for (k, st) in &self.edits {
            match st {
                FieldBufState::Unmodified(_) => {}
                FieldBufState::Edited(v) => {
                    out.insert(k.clone(), FieldEdit::Set(v.clone()));
                }
                FieldBufState::Cleared => {
                    out.insert(k.clone(), FieldEdit::Clear);
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

#[derive(Default)]
pub struct ArtworkState {
    pub loaded_for: Option<PathBuf>,
    pub raw: Option<(Vec<u8>, String, u32, u32)>,
    pub preview_img: Option<Arc<RenderImage>>,
    pub staged: Option<CoverEdit>,
    pub staged_img: Option<Arc<RenderImage>>,
    pub loading: bool,
}

impl std::fmt::Debug for ArtworkState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtworkState").field("loading", &self.loading).field("has_staged", &self.staged.is_some()).finish()
    }
}

impl ArtworkState {
    pub fn reset(&mut self) {
        self.loaded_for = None;
        self.raw = None;
        self.preview_img = None;
        self.staged = None;
        self.staged_img = None;
        self.loading = false;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineSourceFilter {
    #[default]
    All,
    MusicBrainz,
    ITunes,
    Discogs,
}

#[derive(Debug, Default)]
pub struct OnlineState {
    pub source: OnlineSourceFilter,
    pub artist: String,
    pub album: String,
    pub barcode: String,
    pub search_gen: u64,
    pub searching: bool,
    pub fetching_release: bool,
    pub candidates: Vec<ReleaseCandidate>,
    pub selected: Option<OnlineRelease>,
    pub error: Option<String>,
}
