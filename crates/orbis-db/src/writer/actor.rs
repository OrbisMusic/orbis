//! The writer thread: owns the only read-write connection and runs one op at a time. A queue save runs one batch per
//! step, and any op that arrives meanwhile runs before the next batch, so a long save never stalls other writes.

use super::{ANALYSIS_FAILED, IngestTrack};
use crate::Result;
use crate::bookmarks_and_profiles::{exec_delete_bookmark, exec_save_bookmark, exec_save_credits_batch, exec_save_device_profile, exec_set_track_tag};
use crate::catalog::display::{self, Refreshed};
use crate::editions::set_preferred_edition;
use crate::queue_store::{QueueModel, QueueSave, QueueStore, SAVE_BATCH};
use crate::user_state::SyncedState;
use crate::writer_ops::{
    exec_ingest_batch, exec_reenqueue_all_search, exec_relink_path, exec_remove_tracks, exec_save_analysis, exec_save_work, exec_set_volumes_online,
};
use orbis_types::catalog_keys::Renames;
use orbis_types::{Credit, CurationState, DeviceAudioProfile, LensBookmark, LensCriteria, Movement, PairedDevice, StoreWrite, Track, TrackAnalysis, Work};
use rusqlite::{Connection, params};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

/// Runs on the writer thread with the op's outcome.
pub(super) type Done<T> = Box<dyn FnOnce(Result<T>) + Send>;

/// Told on the writer thread, after each write that changed display columns, the keys the overlay renamed.
pub(super) type Watch = Box<dyn Fn(Renames) + Send>;

#[allow(clippy::large_enum_variant)]
pub(crate) enum WriteOp {
    IngestBatch(Vec<IngestTrack>, Sender<Result<u64>>),
    SaveAnalysis(TrackAnalysis, Sender<Result<()>>),
    MarkAnalysisFailed(String, Sender<Result<()>>),
    SaveWork(Work, Vec<Movement>, Sender<Result<u64>>),
    SetCuration(String, CurationState, Sender<Result<()>>),
    SetOnline(String, bool, Sender<Result<()>>),
    RelinkPath(String, PathBuf, Sender<Result<bool>>),
    RemoveTracks(Vec<String>, bool, Sender<Result<u64>>),
    SetPreferredEdition(String, String, Sender<Result<()>>),
    SetVolumesOnline(Vec<(String, bool)>, Sender<Result<u64>>),
    MarkMissing(Vec<(String, bool)>, Sender<Result<u64>>),
    ReenqueueAllSearch(Sender<Result<u64>>),
    SaveDeviceProfile(DeviceAudioProfile, Sender<Result<()>>),
    SaveBookmark(String, LensCriteria, Sender<Result<LensBookmark>>),
    DeleteBookmark(String, Sender<Result<()>>),
    SetTrackTag(String, String, bool, Sender<Result<()>>),
    SaveCreditsBatch(Vec<Credit>, Sender<Result<u64>>),
    SaveRemoteDevice(PairedDevice, String, Sender<Result<()>>),
    RevokeRemoteDevice(String, Sender<Result<()>>),
    PruneOutbox(u64, Sender<Result<()>>),
    /// Answered through the callback, so whoever waits (the UI, a socket client) is told directly.
    Store(StoreWrite, Done<bool>),
    SyncDisplay(Arc<Vec<Track>>, Sender<Result<()>>),
    /// One step of the launch pass over the display columns: the rows after this `track_row`; the next one, or `None` at the end.
    RefreshDisplay(i64, Sender<Result<Option<i64>>>),
    /// One batch of the metadata queue's first pass; `false` at the end.
    BackfillEnrich(Sender<Result<bool>>),
    WatchDisplay(Watch),
    SaveQueue(Arc<QueueModel>, u64, u64, Sender<Result<()>>),
    SaveQueueSlot(u64, u64, Sender<Result<()>>),
    Backup(crate::backup::BackupOp, Sender<Result<()>>),
    TagOp(crate::tag_undo::TagDbOp, Sender<Result<()>>),
    PopTagUndo(Sender<Result<Option<(orbis_types::TagUndoSummary, crate::tag_undo::TagUndoPayload)>>>),
}

/// The queue save in progress and who waits for it.
type QueueJob = (QueueSave<Arc<QueueModel>>, Sender<Result<()>>);

/// Serves ops until every sender is gone; a queue save in progress is finished first.
pub(super) fn run(mut conn: Connection, rx: &Receiver<WriteOp>, generation: &AtomicU64, restores: &AtomicU64) {
    // What the session's table mirror holds after the last save (see `user_state`).
    let mut synced = None;
    let mut job: Option<QueueJob> = None;
    let mut watch: Option<Watch> = None;
    loop {
        let op = if job.is_some() {
            match rx.try_recv() {
                Ok(op) => op,
                Err(TryRecvError::Empty) => {
                    step(&conn, &mut job);
                    continue;
                }
                Err(TryRecvError::Disconnected) => {
                    while job.is_some() {
                        step(&conn, &mut job);
                    }
                    break;
                }
            }
        } else {
            match rx.recv() {
                Ok(op) => op,
                Err(_) => break,
            }
        };
        // A panicking op drops its reply (the caller gets an error); the actor keeps serving.
        if catch_unwind(AssertUnwindSafe(|| exec(&mut conn, &mut synced, generation, restores, &mut job, &mut watch, op))).is_err() {
            eprintln!("orbis: db writer op panicked; continuing");
        }
    }
}

/// One step of the pending queue save; its caller is answered once the swap is done or a step fails.
fn step(conn: &Connection, job: &mut Option<QueueJob>) {
    let Some((save, _)) = job.as_mut() else { return };
    let outcome = catch_unwind(AssertUnwindSafe(|| save.step(conn)));
    if matches!(outcome, Ok(Ok(false))) {
        return;
    }
    if let Some((_, reply)) = job.take()
        && let Ok(done) = outcome
    {
        let _ = reply.send(done.map(|_| ()));
    }
}

/// Moves the catalog generation when the op changed rows (listings opened before it are closed).
fn catalog_moved(conn: &Connection, before: u64, generation: &AtomicU64) {
    if conn.total_changes() != before {
        generation.fetch_add(1, Ordering::Release);
    }
}

/// Tells the watcher what a write changed on screen.
fn shown(watch: &Option<Watch>, out: Refreshed) {
    if out.changed
        && let Some(w) = watch
    {
        w(out.renames);
    }
}

fn with_display<T>(
    conn: &mut Connection,
    before: u64,
    generation: &AtomicU64,
    watch: &Option<Watch>,
    r: Sender<Result<T>>,
    f: impl FnOnce(&mut Connection, &mut Refreshed) -> Result<T>,
) {
    let mut out = Refreshed::default();
    let done = f(conn, &mut out);
    catalog_moved(conn, before, generation);
    shown(watch, out);
    let _ = r.send(done);
}

#[allow(clippy::too_many_arguments)] // the actor's state, passed apart so each op borrows only what it needs
fn exec(
    conn: &mut Connection,
    synced: &mut Option<SyncedState>,
    generation: &AtomicU64,
    restores: &AtomicU64,
    job: &mut Option<QueueJob>,
    watch: &mut Option<Watch>,
    op: WriteOp,
) {
    let before = conn.total_changes();
    match op {
        WriteOp::IngestBatch(items, r) => with_display(conn, before, generation, watch, r, |c, out| exec_ingest_batch(c, &items, out)),
        WriteOp::SaveAnalysis(an, r) => {
            let _ = r.send(exec_save_analysis(conn, &an));
        }
        WriteOp::MarkAnalysisFailed(id, r) => {
            let _ = r.send(conn.execute("INSERT INTO track_analysis (track_id, mel_json) SELECT ?2, ?1 WHERE EXISTS (SELECT 1 FROM tracks WHERE id = ?2) ON CONFLICT(track_id) DO UPDATE SET mel_json = excluded.mel_json", params![ANALYSIS_FAILED, id]).map(|_| ()).map_err(Into::into));
        }
        WriteOp::SaveWork(w, mvs, r) => {
            let _ = r.send(exec_save_work(conn, &w, &mvs));
        }
        WriteOp::SetCuration(id, st, r) => {
            let _ = r.send(conn.execute("UPDATE tracks SET curation_state = ?1 WHERE id = ?2", params![st.as_str(), id]).map(|_| ()).map_err(Into::into));
        }
        WriteOp::SetOnline(id, on, r) => {
            let _ = r.send(conn.execute("UPDATE tracks SET is_online = ?1 WHERE id = ?2", params![i64::from(on), id]).map(|_| ()).map_err(Into::into));
        }
        WriteOp::RelinkPath(fp, path, r) => with_display(conn, before, generation, watch, r, |c, out| exec_relink_path(c, &fp, &path, out)),
        WriteOp::RemoveTracks(ids, force, r) => with_display(conn, before, generation, watch, r, |c, out| exec_remove_tracks(c, &ids, force, out)),
        WriteOp::SetPreferredEdition(ck, ed, r) => {
            let _ = r.send(set_preferred_edition(conn, &ck, &ed));
        }
        WriteOp::SetVolumesOnline(vols, r) => with_display(conn, before, generation, watch, r, |c, out| exec_set_volumes_online(c, &vols, out)),
        WriteOp::MarkMissing(flags, r) => with_display(conn, before, generation, watch, r, |c, out| crate::reconcile::exec_mark_missing(c, &flags, out)),
        WriteOp::ReenqueueAllSearch(r) => {
            let _ = r.send(exec_reenqueue_all_search(conn));
        }
        WriteOp::SaveDeviceProfile(p, r) => {
            let _ = r.send(exec_save_device_profile(conn, &p));
        }
        WriteOp::SaveBookmark(n, c, r) => {
            let _ = r.send(exec_save_bookmark(conn, &n, &c));
        }
        WriteOp::DeleteBookmark(id, r) => {
            let _ = r.send(exec_delete_bookmark(conn, &id));
        }
        WriteOp::SetTrackTag(tid, tag, on, r) => {
            let _ = r.send(exec_set_track_tag(conn, &tid, &tag, on));
        }
        WriteOp::SaveCreditsBatch(cs, r) => {
            let _ = r.send(exec_save_credits_batch(conn, &cs));
        }
        WriteOp::SaveRemoteDevice(dev, hash, r) => {
            let _ = r.send(
                conn.execute(
                    "INSERT OR REPLACE INTO remote_devices (id, name, token_hash, created_at, revoked) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![dev.id, dev.name, hash, dev.created_at as i64, i64::from(dev.revoked)],
                )
                .map(|_| ())
                .map_err(Into::into),
            );
        }
        WriteOp::RevokeRemoteDevice(id, r) => {
            let _ = r.send(conn.execute("UPDATE remote_devices SET revoked = 1 WHERE id = ?1", params![id]).map(|_| ()).map_err(Into::into));
        }
        WriteOp::PruneOutbox(max_seq, r) => {
            let capped = max_seq.min(i64::MAX as u64) as i64;
            let _ = r.send(conn.execute("DELETE FROM search_outbox WHERE seq <= ?1", params![capped]).map(|_| ()).map_err(Into::into));
        }
        WriteOp::Backup(op, r) => {
            if crate::backup::exec_op(conn, op, synced, generation, r) {
                restores.fetch_add(1, Ordering::AcqRel);
                // A save still in progress holds the old database's rows.
                if let Some((_, older)) = job.take() {
                    let _ = older.send(Ok(()));
                }
            }
        }
        WriteOp::TagOp(op, r) => with_display(conn, before, generation, watch, r, |c, out| crate::tag_undo::exec_tag_op(c, generation, op, out)),
        WriteOp::PopTagUndo(r) => {
            let _ = r.send(crate::tag_undo::exec_pop_undo(conn));
        }
        WriteOp::Store(w, done) => {
            let mut out = Refreshed::default();
            let result = crate::store_ops::exec_store(conn, synced, generation, &w, &mut out);
            shown(watch, out);
            done(result);
        }
        WriteOp::SyncDisplay(tracks, r) => {
            let done = crate::catalog::sync_display(conn, &tracks);
            catalog_moved(conn, before, generation);
            let _ = r.send(done);
        }
        WriteOp::RefreshDisplay(after, r) => {
            let mut out = Refreshed::default();
            let done = display::refresh_after(conn, after, &mut out);
            catalog_moved(conn, before, generation);
            shown(watch, out);
            let _ = r.send(done);
        }
        WriteOp::BackfillEnrich(r) => {
            let _ = r.send(crate::enrich_jobs::backfill(conn));
        }
        WriteOp::WatchDisplay(w) => *watch = Some(w),
        WriteOp::SaveQueue(_, _, epoch, r) | WriteOp::SaveQueueSlot(_, epoch, r) if epoch != restores.load(Ordering::Acquire) => {
            let _ = r.send(Ok(()));
        }
        WriteOp::SaveQueue(model, slot, _, r) => {
            // A newer copy supersedes one still being written.
            if let Some((_, older)) = job.take() {
                let _ = older.send(Ok(()));
            }
            *job = Some((QueueSave::new(model, slot, SAVE_BATCH), r));
        }
        WriteOp::SaveQueueSlot(slot, _, r) => match job {
            // The swap writes the slot, so a slot saved now would be overwritten by the older one.
            Some((save, _)) => {
                save.slot = slot;
                let _ = r.send(Ok(()));
            }
            None => {
                let _ = r.send(QueueStore::save_slot(conn, slot));
            }
        },
    }
}
