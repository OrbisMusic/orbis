//! The library watcher's events: retagged files are re-read, moved ones relinked, gone ones flagged; the catalog says
//! which files it knows.

use super::{READ_BATCH, ingested_by_id};
use crate::core_bus::OrbisCore;
use orbis_db::OrbisDb;
use orbis_library::{fingerprint_file, reconcile_online_volumes};
use orbis_types::track_id_for_path;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

/// Files taken from one folder event (a moved-in folder is relinked by this many files; the periodic scan finds the rest).
const MAX_FOLDER_FILES: usize = 5_000;
/// Changed files whose tags one poll re-reads on the core thread.
const MAX_RETAGS_PER_POLL: usize = 256;

impl OrbisCore {
    pub(crate) fn poll_watcher(&mut self, force_volume_reconcile: bool) {
        let Some(ref mut w) = self.watcher else { return };
        let changed = w.poll_changed_paths();
        // shortcut: dropped paths are checked for missing files only; new files wait for the next folder scan;
        // start one here if a copy of more than 50,000 files must show at once.
        let overflowed = w.take_overflow();
        let volumes_changed = w.volumes_changed() | force_volume_reconcile;
        let (mut files, mut gone) = (Vec::new(), Vec::new());
        // A folder renamed, moved in or trashed in Finder is reported as the folder alone, never its files.
        let mut folders = Vec::new();
        for path in changed {
            if path.is_file() {
                files.push(path);
            } else if path.is_dir() {
                folders.push(path);
            } else if !path.exists() {
                gone.push(path);
            }
        }
        let known = catalog_ids_at(&self.db, &files);
        let (mut retagged, mut unknown, mut later) = (Vec::new(), Vec::new(), Vec::new());
        for path in files {
            if self.is_recent_tag_write(&path) {
                continue;
            }
            if known.contains(&track_id_for_path(&path)) {
                // Tag reads run on this thread: past the cap the rest waits for the next poll, so play/pause never stalls behind a bulk retag.
                if retagged.len() >= MAX_RETAGS_PER_POLL {
                    later.push(path);
                    continue;
                }
                retagged.extend(orbis_db::scanner::read_track_from_path(&path));
            } else {
                unknown.push(path);
            }
        }
        if !later.is_empty()
            && let Some(ref mut w) = self.watcher
        {
            w.requeue(later);
        }
        let gone_ids = catalog_ids_at(&self.db, &gone);
        let moved = !unknown.is_empty();
        // Folder walks, offline flags and fingerprints run off the core thread, one batch at a time, at utility QoS
        // and `SCAN_CPU_SHARE`: a copy of thousands of files must not freeze play/pause or take a whole core.
        if moved || !folders.is_empty() || !gone_ids.is_empty() {
            let db = self.db.clone();
            let ids: Vec<String> = gone_ids.iter().cloned().collect();
            let _ = std::thread::Builder::new().name("orbis-relink".into()).spawn(move || relink(&db, &ids, &folders, unknown));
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
        // A gone folder holding catalog files: its tracks are found missing by the check.
        let folder_gone = gone.iter().any(|p| self.db.has_tracks_under(p).unwrap_or(false));
        if volumes_changed || !gone_ids.is_empty() || folder_gone || moved || overflowed {
            self.spawn_reconcile();
        }
    }
}

/// One relink batch at a time: the next waits for the running one.
static RELINK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Marks `gone` offline first, so a move ends up online, then relinks the unknown files by fingerprint; files inside
/// a changed folder count only when the catalog does not know them (a moved-in folder).
fn relink(db: &OrbisDb, gone: &[String], folders: &[PathBuf], mut unknown: Vec<PathBuf>) {
    let _one = RELINK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    orbis_analysis::set_utility_qos();
    for id in gone {
        let _ = db.set_online(id, false);
    }
    for dir in folders {
        let in_folder = orbis_db::scanner::audio_files_under(dir, MAX_FOLDER_FILES);
        let known = catalog_ids_at(db, &in_folder);
        unknown.extend(in_folder.into_iter().filter(|p| !known.contains(&track_id_for_path(p))));
    }
    for path in unknown {
        let t0 = Instant::now();
        if let Ok(fp) = fingerprint_file(&path) {
            let _ = db.relink_by_fingerprint(&fp, &path);
        }
        std::thread::sleep(orbis_db::scanner::throttle(t0.elapsed()));
    }
}

/// The ids of the catalog tracks at `paths`: a scanned file's id comes from its path, as the scanner knows it.
fn catalog_ids_at(db: &OrbisDb, paths: &[PathBuf]) -> HashSet<String> {
    let ids: Vec<String> = paths.iter().map(|p| track_id_for_path(p)).collect();
    ids.chunks(READ_BATCH).flat_map(|ids| db.rows_for_ids(ids).unwrap_or_default()).map(|(id, ..)| id).collect()
}
