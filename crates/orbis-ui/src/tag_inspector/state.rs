pub use super::phase2_state::{ArtworkState, ExtendedState, InspectorFocus, OnlineSourceFilter, OnlineState};
pub use super::selection::SelectionState;
pub use super::tools_state::ToolsState;
use orbis_types::{AggregatedValue, TagFieldId, TagFormPatch, TagInspectionSummary, TagPlanPreviewResult, TagTarget, TagUndoSummary, Track};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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

#[derive(Debug, Default)]
pub struct TagInspectorState {
    pub open: bool,
    pub expanded: bool,
    pub tab: InspectorTab,
    pub target: Option<TagTarget>,
    pub target_label: String,
    pub selection: SelectionState,
    pub summary: Option<TagInspectionSummary>,
    pub loading: bool,
    pub inspect_cancel: Option<Arc<AtomicBool>>,
    pub fields: BTreeMap<TagFieldId, FieldBufState>,
    pub focus: Option<InspectorFocus>,
    pub extended_open: bool,
    pub preview: Option<TagPlanPreviewResult>,
    pub preview_busy: bool,
    pub error: Option<String>,
    pub active_job: Option<(u64, u64, u64, u64)>,
    pub latest_undo: Option<TagUndoSummary>,
    pub ext: ExtendedState,
    pub art: ArtworkState,
    pub online: OnlineState,
    pub tools: ToolsState,
}

impl TagInspectorState {
    pub fn from_track_for_test(tr: &Track) -> Self {
        let mut st = Self { open: true, target: Some(TagTarget::TrackIds { ids: vec![tr.id.clone()] }), ..Default::default() };
        st.fields.insert(TagFieldId::Title, FieldBufState::Unmodified(AggregatedValue::Same(tr.title.clone())));
        st.fields.insert(TagFieldId::Artist, FieldBufState::Unmodified(AggregatedValue::Same(tr.artist.clone())));
        st.fields.insert(TagFieldId::Album, FieldBufState::Unmodified(AggregatedValue::Same(tr.album.clone())));
        st.fields.insert(TagFieldId::Genre, FieldBufState::Unmodified(AggregatedValue::Same(tr.genre.clone())));
        st
    }

    pub fn reset_for_target(&mut self, target: Option<TagTarget>, label: String) {
        self.target = target;
        self.target_label = label;
        self.summary = None;
        self.fields.clear();
        self.focus = None;
        self.preview = None;
        self.preview_busy = false;
        self.error = None;
        self.loading = self.target.is_some();
        self.ext = ExtendedState::default();
        self.art.reset();
    }

    pub fn apply_summary(&mut self, sum: TagInspectionSummary) {
        self.loading = false;
        if sum.fields.iter().any(|(k, v)| k.is_classical_or_credit() && !matches!(v, AggregatedValue::Empty)) {
            self.extended_open = true;
        }
        for fid in TagFieldId::ALL {
            let agg = sum.fields.get(&fid).cloned().unwrap_or(AggregatedValue::Empty);
            match self.fields.get(&fid) {
                Some(FieldBufState::Edited(_)) | Some(FieldBufState::Cleared) => {}
                _ => {
                    self.fields.insert(fid, FieldBufState::Unmodified(agg));
                }
            }
        }
        self.ext.apply_summary(&sum.extended);
        if self.online.artist.is_empty()
            && let Some(AggregatedValue::Same(a)) = sum.fields.get(&TagFieldId::Artist).or_else(|| sum.fields.get(&TagFieldId::AlbumArtist))
        {
            self.online.artist = a.clone();
        }
        if self.online.album.is_empty()
            && let Some(AggregatedValue::Same(al)) = sum.fields.get(&TagFieldId::Album)
        {
            self.online.album = al.clone();
        }
        self.summary = Some(sum);
    }

    pub fn active_core_field(&self) -> Option<TagFieldId> {
        match self.focus {
            Some(InspectorFocus::Core(f)) => Some(f),
            _ => None,
        }
    }

    pub fn display_value(&self, f: TagFieldId) -> &str {
        self.fields.get(&f).map_or("", FieldBufState::display_value)
    }

    pub fn is_mixed(&self, f: TagFieldId) -> bool {
        matches!(self.fields.get(&f), Some(FieldBufState::Unmodified(AggregatedValue::Mixed { .. })))
    }

    pub fn is_cleared(&self, f: TagFieldId) -> bool {
        matches!(self.fields.get(&f), Some(FieldBufState::Cleared))
    }

    pub fn has_dirty_edits(&self) -> bool {
        self.fields.values().any(FieldBufState::is_dirty)
    }

    pub fn discard_edits(&mut self) {
        let prev_sum = self.summary.clone();
        self.fields.clear();
        self.ext.edits.clear();
        self.art.staged = None;
        self.art.staged_img = None;
        self.tools.selected_group_ids.clear();
        self.tools.fix_cp1258 = false;
        self.tools.trim_spaces = false;
        self.tools.strip_prefix = false;
        self.tools.case_mode = None;
        self.tools.replace_from.clear();
        self.tools.replace_to.clear();
        self.preview = None;
        self.error = None;
        if let Some(s) = prev_sum {
            self.apply_summary(s);
        }
    }

    pub fn clear_field(&mut self, f: TagFieldId) {
        self.fields.insert(f, FieldBufState::Cleared);
        self.preview = None;
    }

    pub fn revert_field(&mut self, f: TagFieldId) {
        let agg = self.summary.as_ref().and_then(|s| s.fields.get(&f).cloned()).unwrap_or(AggregatedValue::Empty);
        self.fields.insert(f, FieldBufState::Unmodified(agg));
        self.preview = None;
    }

    pub fn set_field_text(&mut self, f: TagFieldId, val: impl Into<String>) {
        self.fields.insert(f, FieldBufState::Edited(val.into()));
        self.preview = None;
    }

    pub fn active_buf_mut(&mut self) -> Option<&mut String> {
        match self.focus.clone()? {
            InspectorFocus::Core(f) => promote_buf(&mut self.fields, f),
            InspectorFocus::Ext(k) => promote_buf(&mut self.ext.edits, k),
            InspectorFocus::NewExtKey => Some(&mut self.ext.new_key),
            InspectorFocus::NewExtVal => Some(&mut self.ext.new_val),
            InspectorFocus::OnlineArtist => Some(&mut self.online.artist),
            InspectorFocus::OnlineAlbum => Some(&mut self.online.album),
            InspectorFocus::OnlineBarcode => Some(&mut self.online.barcode),
            InspectorFocus::ToolPattern => Some(&mut self.tools.pattern),
            InspectorFocus::ToolReplaceFrom => Some(&mut self.tools.replace_from),
            InspectorFocus::ToolReplaceTo => Some(&mut self.tools.replace_to),
            InspectorFocus::ToolSeqStart => Some(&mut self.tools.start_str),
        }
    }

    pub fn cycle_field(&mut self, backward: bool) {
        let list: Vec<TagFieldId> = TagFieldId::ALL.into_iter().filter(|f| self.extended_open || !f.is_classical_or_credit()).collect();
        if list.is_empty() {
            return;
        }
        let cur = self.active_core_field();
        let next = match cur.and_then(|c| list.iter().position(|f| *f == c)) {
            Some(i) if backward => list[(i + list.len() - 1) % list.len()],
            Some(i) => list[(i + 1) % list.len()],
            None => list[0],
        };
        self.focus = Some(InspectorFocus::Core(next));
    }

    pub fn build_form_patch(&self) -> Option<TagFormPatch> {
        let mut patch = TagFormPatch::default();
        for (&f, st) in &self.fields {
            match st {
                FieldBufState::Unmodified(_) => {}
                FieldBufState::Edited(v) => patch.set(f, v.clone()),
                FieldBufState::Cleared => patch.clear(f),
            }
        }
        (!patch.is_empty()).then_some(patch)
    }
}

fn promote_buf<K: Ord>(map: &mut BTreeMap<K, FieldBufState>, key: K) -> Option<&mut String> {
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
