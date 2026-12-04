use crate::core_ops::refresh_tags_in_db;
use orbis_db::OrbisDb;
use orbis_db::scanner::read_track_from_path;
use orbis_library::read_file_tag_snapshot;
use orbis_types::{FieldEdit, TagFieldId, TagFormPatch, Track};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::SystemTime;

pub(super) struct AppliedOutcome {
    pub has_diffs: bool,
    pub undo_fields: Vec<(TagFieldId, Option<String>)>,
    pub undo_extended: Vec<(String, Option<String>)>,
    pub cover_touched: bool,
    pub post_stamp: Option<(u64, SystemTime)>,
    pub warning: Option<String>,
}

pub(super) fn sync_written_chunk(db: &OrbisDb, written: &[(Track, AppliedOutcome)]) {
    let mut refreshed = Vec::with_capacity(written.len());
    let mut user_edits = Vec::with_capacity(written.len());
    for (old_tr, out) in written {
        let mut fresh = read_track_from_path(&old_tr.audio_path).unwrap_or_else(|| old_tr.clone());
        let touched: Vec<TagFieldId> = out.undo_fields.iter().map(|(f, _)| *f).collect();
        if touched.contains(&TagFieldId::Title)
            && let Ok(snap) = read_file_tag_snapshot(&old_tr.audio_path)
            && let Some(exact_title) = snap.fields.get(&TagFieldId::Title)
        {
            fresh.title = exact_title.clone();
        } else if !touched.contains(&TagFieldId::Title) && fresh.title.eq_ignore_ascii_case(&old_tr.title) {
            fresh.title = old_tr.title.clone();
        }
        refreshed.push(fresh);
        if !touched.is_empty() {
            user_edits.push((old_tr.id.clone(), touched));
        }
    }
    let _ = refresh_tags_in_db(db, &refreshed);
    let _ = db.mark_user_tag_edits(user_edits);
}

pub(super) fn build_revert_form(prev: &[(TagFieldId, Option<String>)]) -> TagFormPatch {
    let fields = prev.iter().map(|(f, val)| (*f, val.as_ref().map_or(FieldEdit::Clear, |v| FieldEdit::Set(v.clone())))).collect();
    TagFormPatch { fields }
}

pub(super) fn build_revert_extended(prev: &[(String, Option<String>)]) -> BTreeMap<String, FieldEdit<String>> {
    prev.iter().map(|(k, val)| (k.clone(), val.as_ref().map_or(FieldEdit::Clear, |v| FieldEdit::Set(v.clone())))).collect()
}

pub(super) fn record_cover_paths(out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>, tr: &Track) {
    if out.len() < 500 && seen.insert(tr.audio_path.clone()) {
        out.push(tr.audio_path.clone());
    }
    if let Some(cp) = &tr.cover_path
        && out.len() < 500
        && seen.insert(cp.clone())
    {
        out.push(cp.clone());
    }
}

#[derive(Default)]
pub(super) struct RenameTracker {
    albums: BTreeMap<String, Vec<String>>,
    artists: BTreeMap<String, Vec<String>>,
}

impl RenameTracker {
    pub(super) fn record(&mut self, tr: &Track) {
        self.albums.entry(tr.cluster_key()).or_default().push(tr.id.clone());
        self.artists.entry(orbis_types::catalog_keys::artist_key(&tr.artist)).or_default().push(tr.id.clone());
    }

    pub(super) fn resolve(self, db: &OrbisDb) -> orbis_types::catalog_keys::Renames {
        if self.albums.is_empty() && self.artists.is_empty() {
            return Default::default();
        }
        db.detect_full_renames(&self.albums.into_iter().collect::<Vec<_>>(), &self.artists.into_iter().collect::<Vec<_>>()).unwrap_or_default()
    }
}
