//! Library work the core runs off its thread at utility QoS and a quarter of one core: the folder scan
//! (`OrbisCommand::ScanFolders`) and the missing-file check (`orbis_db::reconcile_missing`).

use crate::core_bus::OrbisCore;
use crate::core_ops::{ingest_into_db, ingested_by_id};
use orbis_db::OrbisDb;
use orbis_db::scanner::{MAX_SCAN_FILES, scan_music_folder};
use orbis_search::SearchIndex;
use orbis_types::{CoreEvent, OrbisResponse, StoreWrite, Track};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// During a scan the search index commits at most this often; the end of the scan always commits.
const INDEX_SYNC_EVERY: Duration = Duration::from_secs(5);

enum ScanMsg {
    /// Saved and ingested; the core adopts it like `IngestTracks`, with the rows it had ingested before the save.
    Batch(Vec<Track>, HashMap<String, Track>),
    Done {
        saved: bool,
    },
}

enum ReconcileMsg {
    /// Files came back: their rows are listed again.
    Back,
    /// The pass ended; how many rows it changed.
    Done(u64),
}

/// A running scan, and the tracks the core adopted that the caller has not collected yet.
pub(crate) struct ScanJob {
    rx: Receiver<ScanMsg>,
    found: Vec<Track>,
    done: bool,
    saved: bool,
    /// Ids the scan must not import; tracks the user removes while it runs join it.
    skip: Arc<Mutex<HashSet<String>>>,
}

/// The core's background library work; each kind runs once at a time.
#[derive(Default)]
pub(crate) struct Background {
    scan: Option<ScanJob>,
    /// The running missing-file check.
    reconcile: Option<Receiver<ReconcileMsg>>,
    pub(crate) tag_job: Option<crate::tag_job::TagJob>,
    pub(crate) next_tag_job_id: u64,
    pub(crate) recent_tag_writes: std::sync::Arc<std::sync::Mutex<crate::tag_job::RecentTagWrites>>,
}

impl OrbisCore {
    /// Starts a scan unless one runs, then hands over what it imported since the last call.
    pub(crate) fn handle_scan_folders(&mut self, paths: Vec<String>, unchanged_since: u64, skip_ids: Vec<String>) -> OrbisResponse {
        if self.background.scan.is_none() {
            match start_scan(self.db.clone(), self.search.clone(), distinct_roots(paths), unchanged_since, skip_ids.into_iter().collect()) {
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

    /// Tracks removed while a scan runs must not come back when it reaches their folder.
    pub(crate) fn skip_in_scan(&self, ids: &[String]) {
        if let Some(job) = &self.background.scan {
            job.skip.lock().unwrap_or_else(PoisonError::into_inner).extend(ids.iter().cloned());
        }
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
            match orbis_db::reconcile_missing(&db, &mut |_: Vec<String>| {
                let _ = tx.send(ReconcileMsg::Back);
            }) {
                Ok(changed) => {
                    let _ = tx.send(ReconcileMsg::Done(changed));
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
        let mut library_changed = false;
        while let Some(rx) = &self.background.reconcile {
            match rx.try_recv() {
                // Returning files show at once (listings reopen on `LibraryUpdated`), not at the end of a long pass.
                Ok(ReconcileMsg::Back) => library_changed = true,
                Ok(ReconcileMsg::Done(changed)) => {
                    self.background.reconcile = None;
                    library_changed |= changed > 0;
                }
                Err(TryRecvError::Disconnected) => self.background.reconcile = None,
                Err(TryRecvError::Empty) => break,
            }
        }
        if library_changed {
            self.forget_cached_tracks();
            self.emit(CoreEvent::LibraryUpdated { track_count: self.library_len });
        }
        let Some(job) = self.background.scan.as_mut() else { return };
        // Every batch that arrived since the last poll is adopted at once: one ingest, one library event.
        let (mut batch, mut known, mut finished) = (Vec::new(), HashMap::new(), false);
        loop {
            match job.rx.try_recv() {
                Ok(ScanMsg::Batch(more, more_known)) => {
                    job.found.extend_from_slice(&more);
                    batch.extend(more);
                    known.extend(more_known);
                }
                Ok(ScanMsg::Done { saved }) => {
                    job.done = true;
                    job.saved = saved;
                    finished = true;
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
        if !batch.is_empty() {
            let _ = self.handle_ingest_tracks(batch, known, true, false);
        }
        // The analyzer's direct queue is bounded and drops the overflow of a big import: the backfill picks it up.
        if finished {
            self.analyzer.start_backfill();
        }
    }
}

/// The scan thread: each batch is saved to the catalog and ingested through the writer, then handed to the core. A
/// batch that fails to save is dropped (and the scan reports `saved: false`).
fn start_scan(db: OrbisDb, search: Arc<SearchIndex>, roots: Vec<PathBuf>, unchanged_since: u64, skip: HashSet<String>) -> std::io::Result<ScanJob> {
    let (tx, rx) = mpsc::channel();
    let since = UNIX_EPOCH + Duration::from_secs(unchanged_since);
    let skip = Arc::new(Mutex::new(skip));
    let scan_skip = Arc::clone(&skip);
    std::thread::Builder::new().name("orbis-scan".into()).spawn(move || {
        orbis_analysis::set_utility_qos();
        let (mut saved, mut total) = (true, 0_usize);
        let mut index_synced = Instant::now();
        // Files already active in the user catalog that did not change since the last scan are not read again.
        let known = |id: &str| db.has_scanned_track(id);
        for root in &roots {
            let left = MAX_SCAN_FILES.saturating_sub(total);
            if left == 0 {
                break;
            }
            total += scan_music_folder(root, left, &known, since, &mut |mut batch: Vec<Track>| {
                {
                    let skip = scan_skip.lock().unwrap_or_else(PoisonError::into_inner);
                    batch.retain(|t| !skip.contains(&t.id));
                }
                if batch.is_empty() {
                    return;
                }
                let ingested = ingested_by_id(&db, &batch);
                if db.store(StoreWrite::UserTracks(batch.clone())).is_err() || ingest_into_db(&db, &batch).is_err() {
                    saved = false;
                    return;
                }
                let _ = tx.send(ScanMsg::Batch(batch, ingested));
                // The search index follows on this thread, never the core's: a commit at 1M rows takes seconds.
                if index_synced.elapsed() >= INDEX_SYNC_EVERY {
                    let _ = search.sync_from_db(&db);
                    index_synced = Instant::now();
                }
            });
        }
        if total >= MAX_SCAN_FILES {
            eprintln!("orbis: music scan stopped at {MAX_SCAN_FILES} files; library truncated");
        }
        let _ = search.sync_from_db(&db);
        let _ = tx.send(ScanMsg::Done { saved });
    })?;
    Ok(ScanJob { rx, found: Vec::new(), done: false, saved: true, skip })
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
