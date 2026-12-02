//! Library work the core runs off its thread at utility QoS and a quarter of one core: the folder scan
//! (`OrbisCommand::ScanFolders`) and the missing-file check (`orbis_db::reconcile_missing`).

use crate::core_bus::OrbisCore;
use crate::core_ops::ingest_into_db;
use orbis_db::OrbisDb;
use orbis_db::scanner::{MAX_SCAN_FILES, scan_music_folder};
use orbis_types::{CoreEvent, OrbisResponse, StoreWrite, Track};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, UNIX_EPOCH};

enum ScanMsg {
    /// Saved and ingested; the core adopts it like `IngestTracks`.
    Batch(Vec<Track>),
    Done { saved: bool },
}

/// A running scan, and the tracks the core adopted that the caller has not collected yet.
pub(crate) struct ScanJob {
    rx: Receiver<ScanMsg>,
    found: Vec<Track>,
    done: bool,
    saved: bool,
}

/// The core's background library work; each kind runs once at a time.
#[derive(Default)]
pub(crate) struct Background {
    scan: Option<ScanJob>,
    /// The running missing-file check; it answers with how many rows changed.
    reconcile: Option<Receiver<u64>>,
}

impl OrbisCore {
    /// Starts a scan unless one runs, then hands over what it imported since the last call.
    pub(crate) fn handle_scan_folders(&mut self, paths: Vec<String>, unchanged_since: u64, skip_ids: Vec<String>) -> OrbisResponse {
        if self.background.scan.is_none() {
            // shortcut: a copy of every library id for the scan thread, upgrade to a catalog lookup once the core drops `tracks`.
            let known: HashSet<String> = self.track_index.keys().cloned().collect();
            match start_scan(self.db.clone(), distinct_roots(paths), known, unchanged_since, skip_ids.into_iter().collect()) {
                Ok(job) => self.background.scan = Some(job),
                Err(e) => return OrbisResponse::Error { code: "scan_failed".into(), message: e.to_string() },
            }
        }
        self.poll_library_jobs();
        let Some(job) = self.background.scan.as_mut() else {
            return OrbisResponse::Error { code: "scan_failed".into(), message: "scan state lost".into() };
        };
        let (done, saved) = (job.done, job.saved);
        let tracks = std::mem::take(&mut job.found);
        if done {
            self.background.scan = None;
        }
        OrbisResponse::Scanned { tracks, done, saved }
    }

    /// Starts a missing-file check unless one runs (after startup, and on folder or volume events).
    pub(crate) fn spawn_reconcile(&mut self) {
        if self.background.reconcile.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let db = self.db.clone();
        let spawned = std::thread::Builder::new().name("orbis-reconcile".into()).spawn(move || {
            orbis_analysis::set_utility_qos();
            match orbis_db::reconcile_missing(&db) {
                Ok(changed) => {
                    let _ = tx.send(changed);
                }
                Err(e) => eprintln!("orbis: missing-file check stopped: {e}"),
            }
        });
        if spawned.is_ok() {
            self.background.reconcile = Some(rx);
        }
    }

    /// Adopts the scan's new batches and notes finished work; runs on every background poll.
    pub(crate) fn poll_library_jobs(&mut self) {
        if let Some(rx) = &self.background.reconcile {
            match rx.try_recv() {
                Ok(changed) => {
                    self.background.reconcile = None;
                    if changed > 0 {
                        self.emit(CoreEvent::LibraryUpdated { track_count: self.tracks.len() });
                    }
                }
                Err(TryRecvError::Disconnected) => self.background.reconcile = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(job) = self.background.scan.as_mut() else { return };
        let mut batches = Vec::new();
        loop {
            match job.rx.try_recv() {
                Ok(ScanMsg::Batch(batch)) => {
                    job.found.extend_from_slice(&batch);
                    batches.push(batch);
                }
                Ok(ScanMsg::Done { saved }) => {
                    job.done = true;
                    job.saved = saved;
                }
                Err(TryRecvError::Empty) => break,
                // The thread ended without saying so (it panicked): the scan is over and not fully saved.
                Err(TryRecvError::Disconnected) => {
                    if !job.done {
                        job.done = true;
                        job.saved = false;
                    }
                    break;
                }
            }
        }
        for batch in batches {
            let _ = self.handle_ingest_tracks(batch, true, false);
        }
    }
}

/// The scan thread: each batch is saved to the catalog and ingested through the writer, then handed to the core. A
/// batch that fails to save is dropped (and the scan reports `saved: false`).
fn start_scan(db: OrbisDb, roots: Vec<PathBuf>, known: HashSet<String>, unchanged_since: u64, skip: HashSet<String>) -> std::io::Result<ScanJob> {
    let (tx, rx) = mpsc::channel();
    let since = UNIX_EPOCH + Duration::from_secs(unchanged_since);
    std::thread::Builder::new().name("orbis-scan".into()).spawn(move || {
        orbis_analysis::set_utility_qos();
        let (mut saved, mut total) = (true, 0_usize);
        for root in &roots {
            let left = MAX_SCAN_FILES.saturating_sub(total);
            if left == 0 {
                break;
            }
            total += scan_music_folder(root, left, &known, since, &mut |mut batch: Vec<Track>| {
                batch.retain(|t| !skip.contains(&t.id));
                if batch.is_empty() {
                    return;
                }
                if db.store(StoreWrite::UserTracks(batch.clone())).is_err() {
                    saved = false;
                    return;
                }
                ingest_into_db(&db, &batch);
                let _ = tx.send(ScanMsg::Batch(batch));
            });
        }
        if total >= MAX_SCAN_FILES {
            eprintln!("orbis: music scan stopped at {MAX_SCAN_FILES} files; library truncated");
        }
        let _ = tx.send(ScanMsg::Done { saved });
    })?;
    Ok(ScanJob { rx, found: Vec::new(), done: false, saved: true })
}

/// The folders without repeats and without those inside another one, so no file is imported twice.
fn distinct_roots(paths: Vec<String>) -> Vec<PathBuf> {
    let all: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    all.iter()
        .enumerate()
        .filter(|&(i, root)| !all.iter().enumerate().any(|(j, other)| j != i && root.starts_with(other) && (root != other || j < i)))
        .map(|(_, root)| root.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::distinct_roots;
    use std::path::PathBuf;

    #[test]
    fn nested_and_repeated_folders_are_scanned_once() {
        let roots = distinct_roots(["/m/a", "/m", "/n", "/m", "/n/x/y", "/mm"].map(String::from).to_vec());
        assert_eq!(roots, ["/m", "/n", "/mm"].map(PathBuf::from));
    }
}
