//! The library watcher's events: retagged files are re-read, moved ones relinked, gone ones flagged; the catalog says
//! which files it knows.

use super::{READ_BATCH, ingested_by_id};
use crate::core_bus::OrbisCore;
use orbis_db::OrbisDb;
use orbis_db::scanner::track_id_for_path;
use orbis_library::{fingerprint_file, reconcile_online_volumes};
use std::collections::HashSet;
use std::path::PathBuf;

impl OrbisCore {
    pub(crate) fn poll_watcher(&mut self, force_volume_reconcile: bool) {
        let Some(ref mut w) = self.watcher else { return };
        let changed = w.poll_changed_paths();
        let volumes_changed = w.volumes_changed() | force_volume_reconcile;
        let (mut files, mut gone) = (Vec::new(), Vec::new());
        for path in changed {
            if path.is_file() {
                files.push(path);
            } else if !path.exists() {
                gone.push(path);
            }
        }
        let known = catalog_ids_at(&self.db, &files);
        let (mut retagged, mut unknown) = (Vec::new(), Vec::new());
        for path in files {
            if known.contains(&track_id_for_path(&path)) {
                retagged.extend(orbis_db::scanner::read_track_from_path(&path));
            } else {
                unknown.push(path);
            }
        }
        // Marked offline before the relink thread below queues its writes, so a move ends up online.
        let gone_ids = catalog_ids_at(&self.db, &gone);
        for id in &gone_ids {
            let _ = self.db.set_online(id, false);
        }
        let moved = !unknown.is_empty();
        // A copy of thousands of files must not freeze play/pause: fingerprint moved files off the core thread.
        if moved {
            let db = self.db.clone();
            std::thread::spawn(move || {
                for path in unknown {
                    if let Ok(fp) = fingerprint_file(&path) {
                        let _ = db.relink_by_fingerprint(&fp, &path);
                    }
                }
            });
        }
        if !retagged.is_empty() {
            let known = ingested_by_id(&self.db, &retagged);
            let _ = self.handle_ingest_tracks(retagged, known, false, true);
        }
        if volumes_changed {
            // Off the core thread: listing the volumes walks the whole catalog.
            let db = self.db.clone();
            let _ = std::thread::Builder::new().name("orbis-volumes".into()).spawn(move || {
                if let Ok(roots) = db.library_volumes() {
                    let _ = reconcile_online_volumes(&db, &roots);
                }
            });
        }
        // Gone files are hidden (`missing`), never deleted: an unmounted disk or a move must not cost a row.
        if volumes_changed || !gone_ids.is_empty() || moved {
            self.spawn_reconcile();
        }
        if volumes_changed || !gone_ids.is_empty() {
            self.orbit_cache = None;
        }
    }
}

/// The ids of the catalog tracks at `paths`: a scanned file's id comes from its path, as the scanner knows it.
fn catalog_ids_at(db: &OrbisDb, paths: &[PathBuf]) -> HashSet<String> {
    let ids: Vec<String> = paths.iter().map(|p| track_id_for_path(p)).collect();
    ids.chunks(READ_BATCH).flat_map(|ids| db.rows_for_ids(ids).unwrap_or_default()).map(|(id, ..)| id).collect()
}
