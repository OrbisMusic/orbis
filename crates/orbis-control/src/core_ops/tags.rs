//! Tag edits (`StageTagEdits`): the edited tracks are read from the catalog `READ_BATCH` at a time.

use super::{READ_BATCH, ingest_into_db};
use crate::core_bus::OrbisCore;
use orbis_library::apply_tag_patches;
use orbis_types::{CoreEvent, OrbisResponse, TagPatch, Track};
use std::collections::{HashMap, HashSet};

impl OrbisCore {
    pub(crate) fn handle_stage_tag_edits(&mut self, patches: &[TagPatch], dry_run: bool) -> OrbisResponse {
        let (mut diffs, mut failures) = (Vec::new(), Vec::new());
        for batch in patches.chunks(READ_BATCH) {
            let ids: Vec<String> = batch.iter().map(|p| p.track_id.clone()).collect();
            let tracks = self.db.tracks(&ids).unwrap_or_default();
            let (d, f) = apply_tag_patches(&tracks, batch, dry_run);
            if !dry_run && !d.is_empty() {
                // Sync DB/memory only for files that were actually rewritten on disk.
                let written: HashSet<&str> = d.iter().map(|d| d.track_id.as_str()).collect();
                let applied: Vec<&TagPatch> = batch.iter().filter(|p| written.contains(p.track_id.as_str())).collect();
                if let Err(e) = save_patched(&self.db, tracks, &applied) {
                    failures.push(format!("db sync: {e}"));
                }
            }
            diffs.extend(d);
            failures.extend(f);
        }
        if !dry_run && !diffs.is_empty() {
            self.forget_cached_tracks();
            let _ = self.search.sync_from_db(&self.db);
            self.emit_state_and_ledger();
        }
        if diffs.is_empty() && !failures.is_empty() {
            OrbisResponse::Error { code: "tag_error".into(), message: failures.join("; ") }
        } else {
            if !failures.is_empty() {
                self.emit(CoreEvent::Toast { message: format!("{} tag edit(s) failed: {}", failures.len(), failures.join("; ")) });
            }
            OrbisResponse::TagPreview { applied: !dry_run, diffs }
        }
    }
}

/// `patches` applied to the catalog's `tracks`, in order, and saved through the writer.
fn save_patched(db: &orbis_db::OrbisDb, tracks: Vec<Track>, patches: &[&TagPatch]) -> crate::Result<()> {
    let mut by_id: HashMap<String, Track> = tracks.into_iter().map(|t| (t.id.clone(), t)).collect();
    let mut updated = Vec::new();
    for patch in patches {
        if let Some(tr) = by_id.get_mut(&patch.track_id) {
            if let Some(ref v) = patch.title {
                tr.title = v.clone();
            }
            if let Some(ref v) = patch.artist {
                tr.artist = v.clone();
            }
            if let Some(ref v) = patch.album {
                tr.album = v.clone();
            }
            if let Some(ref v) = patch.genre {
                tr.genre = v.clone();
            }
            updated.push(tr.clone());
        }
    }
    if !updated.is_empty() {
        ingest_into_db(db, &updated)?;
    }
    Ok(())
}
