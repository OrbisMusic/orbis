use super::{current, edit, fresh_dir, ids, open_db, set_queue, snap, tracks};
use crate::{CoreHandle, OrbisCore};
use orbis_db::queue_store::{QueueEntry, QueueModel};
use orbis_types::{OrbisCommand, OrbisResponse, QueueEdit};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn ingest_appends_fresh_tracks_when_asked() {
    let dir = fresh_dir("ingest");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["t1"])).unwrap();
    let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t2", "t1", "t3"]), append_to_queue: true });
    let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t4"]), append_to_queue: false });
    assert_eq!(ids(&core), ["t1", "t2", "t3"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Waits for the core to shut down and flush its pending save of `ids` at `slot`; returns what was saved.
fn saved_after_shutdown(dir: &std::path::Path, core: CoreHandle, ids: &[&str], slot: u64) -> QueueModel {
    drop(core);
    let store = open_db(dir);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some((saved, s)) = store.load_queue().unwrap()
            && s == slot
            && store.ids_for_rows(&(0..saved.len()).filter_map(|i| saved.row_at(i)).collect::<Vec<_>>()).unwrap() == ids
        {
            return saved;
        }
        assert!(Instant::now() < deadline, "the core never saved {ids:?} at {slot}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn restore_drops_tracks_that_left_the_library() {
    let dir = fresh_dir("restore");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["t1", "t2", "t3"])).unwrap();
    set_queue(&core, &["t1", "t2", "t3"], 2);
    let saved = saved_after_shutdown(&dir, core, &["t1", "t2", "t3"], 2);
    assert_eq!(saved.len(), 3);
    // t2 is gone from the library (its catalog row) at the next start: the slot stays on t3.
    let db = open_db(&dir);
    assert_eq!(db.forget_tracks(vec!["t2".into()]).unwrap(), 1);
    let core = OrbisCore::start(&dir, db, tracks(&["t1", "t3"])).unwrap();
    let s = snap(&core, OrbisCommand::GetSnapshot);
    assert_eq!((s.queue_len, s.slot, current(&s)), (2, 1, "t3"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flush_writes_the_moved_slot_before_answering() {
    let dir = fresh_dir("slot-save");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["t1", "t2", "t3"])).unwrap();
    set_queue(&core, &["t1", "t2", "t3"], 0);
    core.send_blocking(OrbisCommand::FlushQueue);
    snap(&core, OrbisCommand::Next);
    assert!(matches!(core.send_blocking(OrbisCommand::FlushQueue), OrbisResponse::Ok { .. }));
    let (q, slot) = open_db(&dir).load_queue().unwrap().unwrap();
    assert_eq!((q.len(), slot), (3, 1), "flushed before the answer");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn removed_rows_are_skipped_without_moving_slot() {
    let dir = fresh_dir("gone-row");
    let db = open_db(&dir);
    let core = OrbisCore::start(&dir, db.clone(), tracks(&["a", "b", "c"])).unwrap();
    set_queue(&core, &["a", "b", "c"], 0);
    // The next track's catalog row goes behind the core's back (the core's library still lists it).
    assert_eq!(db.forget_tracks(vec!["b".into()]).unwrap(), 1);
    let s = snap(&core, OrbisCommand::Next);
    assert_eq!((s.slot, current(&s), s.queue_len), (2, "c", 3), "b is skipped; the rows keep their positions");
    assert_eq!(ids(&core), ["a", "", "c"], "a gone row reads as an empty id, so the window keeps its positions");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn removing_tracks_drops_their_queue_rows_before_the_rows_go() {
    let dir = fresh_dir("rm-tracks");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["a", "b", "c"])).unwrap();
    set_queue(&core, &["a", "b", "c", "b"], 2);
    assert!(matches!(core.send_blocking(OrbisCommand::RemoveTracks { track_ids: vec!["b".into()] }), OrbisResponse::Ok { .. }));
    // The UI's follow-up finds nothing left to remove.
    let s = edit(&core, QueueEdit::RemoveIds { ids: vec!["b".into()] });
    assert_eq!((s.queue_len, s.slot, current(&s)), (2, 1, "c"));
    assert_eq!(ids(&core), ["a", "c"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_full_save_is_retried_instead_of_a_slot_only_write() {
    use crate::queue_ops::save::{SaveJob, run_save_jobs};
    let mut model = QueueModel::default();
    model.replace(vec![QueueEntry::new(1, 1.0), QueueEntry::new(2, 1.0)], None);
    let (mut retry, mut log) = (None, Vec::new());
    let mut fail_next = true;
    let mut full = |m: &Arc<QueueModel>, at: u64| {
        log.push(format!("full {} @{at}", m.len()));
        if std::mem::take(&mut fail_next) {
            return Err(orbis_db::Error::WriterGone);
        }
        Ok(())
    };
    run_save_jobs(vec![SaveJob::Full(Arc::new(model), 0)], &mut retry, &mut full, &mut |_| Ok(()));
    // The next track change only moved the slot: the failed copy is written with it, not just the slot.
    run_save_jobs(vec![SaveJob::Slot(1)], &mut retry, &mut full, &mut |_| panic!("slot-only write over an old queue"));
    assert!(retry.is_none());
    drop(full);
    assert_eq!(log, ["full 2 @0", "full 2 @1"]);
}
