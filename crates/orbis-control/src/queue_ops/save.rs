//! Restoring the saved queue at start and handing edits to the saver thread.

use super::slot_after_removal;
use crate::core_bus::OrbisCore;
use orbis_db::OrbisDb;
use orbis_db::queue_store::{QueueEntry, QueueModel};
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{OrbisResponse, Track};
use std::collections::HashSet;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Queue edits are saved this long after the first unsaved one; later edits ride along.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// Saved rows checked against the catalog per query at start.
const RESTORE_BATCH: u64 = 10_000;

/// What the saver thread writes: the whole queue after an edit, only the slot when just the position moved, or an
/// acknowledgement once everything before it is on disk (app quit).
pub(super) enum SaveJob {
    Full(Arc<QueueModel>, u64),
    Slot(u64),
    Flush(mpsc::Sender<()>),
}

/// The one thread that hands queue saves to the writer actor (see `QueueStore::save`); the newest pending copy wins.
pub(crate) struct QueueSaver {
    tx: mpsc::Sender<SaveJob>,
    thread: JoinHandle<()>,
    /// (rev, slot) last handed to the thread.
    saved: Option<(u64, u64)>,
    dirty_since: Option<Instant>,
}

/// One saver round over what is pending: the newest full copy (or one that failed before), with the newest slot after
/// it; else just the slot; then any flush acks. A failed full copy is kept and retried, so a later slot-only job never
/// lands on an older queue.
pub(super) fn run_save_jobs(
    jobs: impl IntoIterator<Item = SaveJob>,
    retry: &mut Option<(Arc<QueueModel>, u64)>,
    mut save_full: impl FnMut(&Arc<QueueModel>, u64) -> orbis_db::Result<()>,
    mut save_slot: impl FnMut(u64) -> orbis_db::Result<()>,
) {
    let (mut full, mut slot, mut acks) = (retry.take(), None, Vec::new());
    for job in jobs {
        match job {
            SaveJob::Full(model, at) => {
                full = Some((model, at));
                slot = None;
            }
            SaveJob::Slot(at) => slot = Some(at),
            SaveJob::Flush(ack) => acks.push(ack),
        }
    }
    let done = match (full, slot) {
        (Some((model, at)), later) => {
            let at = later.unwrap_or(at);
            let done = save_full(&model, at);
            if done.is_err() {
                *retry = Some((model, at));
            }
            done
        }
        (None, Some(at)) => save_slot(at),
        (None, None) => Ok(()),
    };
    if let Err(e) = done {
        eprintln!("orbis: queue save failed, kept for the next save: {e}");
    }
    for ack in acks {
        let _ = ack.send(());
    }
}

/// Saved rows whose track left the catalog, read back in batches; a failed read prunes nothing.
fn unknown_rows(db: &OrbisDb, queue: &QueueModel) -> HashSet<i64> {
    let mut unknown = HashSet::new();
    for start in (0..queue.len()).step_by(RESTORE_BATCH as usize) {
        let rows: Vec<i64> = (start..queue.len().min(start + RESTORE_BATCH)).filter_map(|i| queue.row_at(i)).collect();
        let Ok(ids) = db.ids_for_rows(&rows) else { continue };
        unknown.extend(rows.iter().zip(&ids).filter(|(_, id)| id.is_empty()).map(|(&row, _)| row));
    }
    unknown
}

/// The saved queue and slot, without tracks that left the catalog; else the library in library order (`tracks`, the
/// start's library, when the catalog lists nothing yet). No saver when the database cannot be opened or read, so a
/// failed read never overwrites the saved queue.
pub(crate) fn restore_queue(db: &OrbisDb, tracks: &[Track]) -> (QueueModel, u64, Option<QueueSaver>) {
    let library_queue = || {
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let mut q = QueueModel::default();
        q.replace(db.rows_for_ids(&ids).unwrap_or_default().into_iter().map(|(_, row, dur)| QueueEntry::new(row, dur)).collect(), None);
        q
    };
    let (mut queue, mut slot, loaded) = match db.load_queue() {
        Ok(Some((q, at))) => (q, at, true),
        Ok(None) => (QueueModel::default(), 0, false),
        Err(e) => {
            eprintln!("orbis: saved queue unreadable, the queue will not be saved: {e}");
            return (library_queue(), 0, None);
        }
    };
    let unknown = unknown_rows(db, &queue);
    let pruned = !unknown.is_empty();
    if pruned {
        let len = queue.len();
        let gone = queue.remove_ids(&unknown);
        slot = slot_after_removal(len, slot, &gone);
    }
    if queue.len() == 0 {
        let order = LibraryQuery { sort: QuerySort::Index, ..Default::default() };
        let entries = db.fill_queue(&order, |_| true).unwrap_or_default();
        // A fresh install's catalog is filled by the UI's first display sync, which may not have run yet.
        if entries.is_empty() {
            queue = library_queue()
        } else {
            queue.replace(entries, None);
        }
    }
    let slot = slot.min(queue.len().saturating_sub(1));
    let (tx, rx) = mpsc::channel::<SaveJob>();
    let (db, epoch) = (db.clone(), db.restore_epoch());
    let spawned = thread::Builder::new().name("orbis-queue-save".into()).spawn(move || {
        let mut retry = None;
        while let Ok(first) = rx.recv() {
            let jobs = std::iter::once(first).chain(rx.try_iter()).collect::<Vec<_>>();
            run_save_jobs(jobs, &mut retry, |m, at| db.save_queue(Arc::clone(m), at, epoch), |at| db.save_queue_slot(at, epoch));
        }
    });
    // What is on disk already counts as saved; a fresh fill or a pruned queue is written by the first poll.
    let saved = (loaded && !pruned && queue.len() > 0).then(|| (queue.rev(), slot));
    let saver = spawned.ok().map(|thread| QueueSaver { tx, thread, saved, dirty_since: None });
    (queue, slot, saver)
}

impl OrbisCore {
    /// Hands the saver what changed once it has been unsaved for `SAVE_DELAY` (or now with `flush`): the whole queue
    /// after an edit, only the slot when just the position moved (a track change must not rewrite a 1M-row queue).
    pub(crate) fn poll_queue_save(&mut self, flush: bool) {
        let mark = (self.queue.rev(), self.slot);
        let Some(saver) = self.queue_saver.as_mut() else { return };
        if saver.saved == Some(mark) {
            saver.dirty_since = None;
            return;
        }
        let since = *saver.dirty_since.get_or_insert_with(Instant::now);
        if flush || since.elapsed() >= SAVE_DELAY {
            let job = match saver.saved {
                Some((rev, _)) if rev == mark.0 => SaveJob::Slot(self.slot),
                _ => SaveJob::Full(Arc::new(self.queue.persist_copy()), self.slot),
            };
            let _ = saver.tx.send(job);
            saver.saved = Some(mark);
            saver.dirty_since = None;
        }
    }

    /// App quit: what is pending goes to disk before the answer (the process may exit right after).
    pub(crate) fn flush_queue(&mut self) -> OrbisResponse {
        self.poll_queue_save(true);
        if let Some(saver) = self.queue_saver.as_ref() {
            let (ack, done) = mpsc::channel();
            if saver.tx.send(SaveJob::Flush(ack)).is_ok() {
                let _ = done.recv_timeout(Duration::from_secs(5));
            }
        }
        OrbisResponse::Ok { message: "queue saved".into() }
    }

    /// On core shutdown: saves what is pending and waits for the write to finish.
    pub(crate) fn close_queue_saver(&mut self) {
        self.poll_queue_save(true);
        if let Some(QueueSaver { tx, thread, .. }) = self.queue_saver.take() {
            drop(tx);
            let _ = thread.join();
        }
    }
}
