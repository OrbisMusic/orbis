pub use super::phase2_state::{ActiveJobScope, ArtworkState, ExtendedState, FieldBufState, InspectorFocus, InspectorTab, OnlineSourceFilter, OnlineState};
use super::phase2_state::promote_buf;
pub use super::selection::SelectionState;
pub use super::tools_state::ToolsState;
use orbis_types::{AggregatedValue, TagFieldId, TagFormPatch, TagInspectionSummary, TagPlanPreviewResult, TagTarget, TagUndoSummary, Track};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[derive(Debug, Default)]
pub struct TagInspectorState {
    pub open: bool,
    pub progress: f32,
    anim_from: f32,
    pub(super) anim_started_at: Option<Instant>,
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
    pub active_job_scope: Option<ActiveJobScope>,
    pub latest_undo: Option<TagUndoSummary>,
    pub ext: ExtendedState,
    pub art: ArtworkState,
    pub online: OnlineState,
    pub tools: ToolsState,
}

impl TagInspectorState {
    pub fn from_track_for_test(tr: &Track) -> Self {
        let mut st = Self { open: true, progress: 1.0, target: Some(TagTarget::TrackIds { ids: vec![tr.id.clone()] }), ..Default::default() };
        st.fields.insert(TagFieldId::Title, FieldBufState::Unmodified(AggregatedValue::Same(tr.title.clone())));
        st.fields.insert(TagFieldId::Artist, FieldBufState::Unmodified(AggregatedValue::Same(tr.artist.clone())));
        st.fields.insert(TagFieldId::Album, FieldBufState::Unmodified(AggregatedValue::Same(tr.album.clone())));
        st.fields.insert(TagFieldId::Genre, FieldBufState::Unmodified(AggregatedValue::Same(tr.genre.clone())));
        st
    }

    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        let now = Instant::now();
        self.anim_from = self
            .anim_started_at
            .map_or(if self.open { 1.0 } else { 0.0 }, |at| crate::output_picker::reveal_eval(self.open, self.anim_from, at, now).0);
        self.open = open;
        self.anim_started_at = Some(now);
    }

    pub fn step_anim(&mut self, now: Instant) -> (f32, bool) {
        let Some(started) = self.anim_started_at else {
            self.progress = if self.open { 1.0 } else { 0.0 };
            return (self.progress, false);
        };
        let (v, moving) = crate::output_picker::reveal_eval(self.open, self.anim_from, started, now);
        self.progress = v;
        if !moving {
            self.anim_started_at = None;
        }
        (v, moving)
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
        self.active_job_scope = None;
        self.online.search_gen = self.online.search_gen.wrapping_add(1);
        self.online.searching = false;
        self.online.fetching_release = false;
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
