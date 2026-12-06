use super::apply::{RenameTracker, build_revert_extended, build_revert_form, record_cover_paths, sync_written_chunk};
use super::plan_exec::{AutoNumberCtx, execute_plan_one};
use super::{RecentTagWrites, TagJobDone, TagJobMsg};
use orbis_db::OrbisDb;
use orbis_db::scanner::throttle;
use orbis_db::tag_undo::{TagUndoPayload, TagUndoTrackOp};
use orbis_library::file_stamp;
use orbis_types::{MAX_EXPLICIT_TAG_IDS, TagPlan, TagTarget, Track};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const TAG_CHUNK: usize = 64;
const MAX_FAILURE_SAMPLES: usize = 10;

pub(super) struct WriteJobSpec {
    pub(super) target: TagTarget,
    pub(super) plan: TagPlan,
    pub(super) label: String,
}

pub(super) fn run_write_job(job_id: u64, db: OrbisDb, recent: Arc<Mutex<RecentTagWrites>>, cancel: Arc<AtomicBool>, spec: WriteJobSpec, tx: Sender<TagJobMsg>) {
    let WriteJobSpec { target, plan, label } = spec;
    let total = db.count_tag_target(&target).unwrap_or(0);
    let (mut done, mut applied, mut failed) = (0_u64, 0_u64, 0_u64);
    let mut failures_sample = Vec::new();
    let mut undo_ops = Vec::new();
    let mut undo_capped = false;
    let mut touched_cover_paths = Vec::new();
    let mut seen_covers = HashSet::new();
    let mut renames = RenameTracker::default();
    let mut auto_ctx = AutoNumberCtx::from_target(&db, &target, &plan);
    let mut after_row = 0_i64;

    loop {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let page = db.resolve_tag_target_ids(&target, after_row, TAG_CHUNK).unwrap_or_default();
        let Some(&(last_row, _)) = page.last() else {
            break;
        };
        after_row = last_row;
        let ids: Vec<String> = page.into_iter().map(|(_, id)| id).collect();
        let busy_since = Instant::now();
        let tracks = db.tracks(&ids).unwrap_or_default();
        let mut written = Vec::new();
        for tr in tracks {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            done += 1;
            match execute_plan_one(&tr, &plan, &mut auto_ctx) {
                Ok(out) if out.has_diffs => {
                    record_recent(&recent, &tr.audio_path, out.post_stamp);
                    if out.cover_touched {
                        record_cover_paths(&mut touched_cover_paths, &mut seen_covers, &tr);
                    }
                    if let Some(w) = &out.warning {
                        failed += 1;
                        push_failure(&mut failures_sample, &tr.id, w);
                    }
                    renames.record(&tr);
                    applied += 1;
                    written.push((tr, out));
                }
                Ok(_) => {}
                Err(e) => {
                    failed += 1;
                    push_failure(&mut failures_sample, &tr.id, &e.to_string());
                }
            }
        }
        let db_changed = !written.is_empty();
        if db_changed {
            sync_written_chunk(&db, &written);
            if !undo_capped {
                let undoable: Vec<_> = written.into_iter().filter(|(_, o)| !o.undo_fields.is_empty() || !o.undo_extended.is_empty()).collect();
                if undo_ops.len() + undoable.len() <= MAX_EXPLICIT_TAG_IDS {
                    for (tr, out) in undoable {
                        undo_ops.push(TagUndoTrackOp {
                            track_id: tr.id,
                            audio_path: tr.audio_path,
                            prev_fields: out.undo_fields,
                            prev_extended: out.undo_extended,
                            post_stamp: out.post_stamp.map(stamp_pair),
                        });
                    }
                } else {
                    undo_ops.clear();
                    undo_capped = true;
                }
            }
        }
        let _ = tx.send(TagJobMsg::Chunk { done, total, failed, db_changed });
        thread::sleep(throttle(busy_since.elapsed()));
    }

    let renames = renames.resolve(&db);
    let tx_id = if undo_capped || undo_ops.is_empty() {
        None
    } else {
        let id = next_tx_id();
        let payload = TagUndoPayload { ops: undo_ops, renames: renames.clone() };
        // A failed save means no undo entry: say so, instead of offering an undo that does not exist.
        match db.record_tag_undo(&id, &label, applied, &payload) {
            Ok(_) => Some(id),
            Err(e) => {
                push_failure(&mut failures_sample, "undo", &format!("the undo entry was not saved: {e}"));
                None
            }
        }
    };
    let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, tx_id, applied, failed, failures_sample, touched_cover_paths, renames }));
}

pub(super) fn run_undo_job(job_id: u64, db: OrbisDb, recent: Arc<Mutex<RecentTagWrites>>, cancel: Arc<AtomicBool>, tx: Sender<TagJobMsg>) {
    let Ok(Some((summary, payload))) = db.load_latest_tag_undo_payload() else {
        let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, ..Default::default() }));
        return;
    };
    let total = payload.ops.len() as u64;
    let (mut done, mut applied, mut failed, mut processed) = (0_u64, 0_u64, 0_u64, 0_usize);
    let mut failures_sample = Vec::new();
    let mut updated_stamps = Vec::new();
    let mut renames = RenameTracker::default();
    // Ops whose revert failed (an offline volume, a locked file) stay in the entry, so a later undo can still apply them.
    let mut kept = Vec::new();

    for chunk in payload.ops.chunks(TAG_CHUNK) {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let busy_since = Instant::now();
        let ids: Vec<String> = chunk.iter().map(|o| o.track_id.clone()).collect();
        let rows: std::collections::HashMap<String, Track> = db.tracks(&ids).unwrap_or_default().into_iter().map(|t| (t.id.clone(), t)).collect();
        let known_stamps = db.known_tag_stamps(&ids).unwrap_or_default();
        let mut written = Vec::new();
        for op in chunk {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            done += 1;
            processed += 1;
            let cur_stamp = file_stamp(&op.audio_path).ok().map(stamp_pair);
            let known = cur_stamp.is_some() && known_stamps.get(&op.track_id).copied() == cur_stamp;
            if op.post_stamp.is_some() && cur_stamp != op.post_stamp && !known {
                failed += 1;
                push_failure(&mut failures_sample, &op.track_id, "file changed on disk; skipped undo");
                continue;
            }
            let Some(tr) = rows.get(&op.track_id).cloned() else {
                failed += 1;
                push_failure(&mut failures_sample, &op.track_id, "track missing in catalog");
                continue;
            };
            let revert = if !op.prev_extended.is_empty() {
                TagPlan::Extended(build_revert_extended(&op.prev_extended))
            } else {
                TagPlan::Form(build_revert_form(&op.prev_fields))
            };
            match execute_plan_one(&tr, &revert, &mut AutoNumberCtx::default()) {
                Ok(out) => {
                    record_recent(&recent, &tr.audio_path, out.post_stamp);
                    if let Some(st) = out.post_stamp.map(stamp_pair) {
                        updated_stamps.push((tr.id.clone(), st));
                    }
                    renames.record(&tr);
                    applied += 1;
                    written.push((tr, out));
                }
                Err(e) => {
                    failed += 1;
                    push_failure(&mut failures_sample, &op.track_id, &e.to_string());
                    kept.push(op.clone());
                }
            }
        }
        let db_changed = !written.is_empty();
        if db_changed {
            sync_written_chunk(&db, &written);
        }
        let _ = tx.send(TagJobMsg::Chunk { done, total, failed, db_changed });
        thread::sleep(throttle(busy_since.elapsed()));
    }

    kept.extend_from_slice(&payload.ops[processed.min(payload.ops.len())..]);
    let remaining = (!kept.is_empty()).then(|| TagUndoPayload { ops: kept, renames: Default::default() });
    if let Err(e) = db.finish_tag_undo(&summary.tx_id, remaining.as_ref(), updated_stamps) {
        push_failure(&mut failures_sample, "undo", &format!("the undo entry was not updated: {e}"));
    }
    let renames = renames.resolve(&db);
    let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, tx_id: Some(summary.tx_id), applied, failed, failures_sample, renames, ..Default::default() }));
}

fn record_recent(recent: &Arc<Mutex<RecentTagWrites>>, path: &std::path::Path, stamp: Option<(u64, SystemTime)>) {
    let mut guard = recent.lock().unwrap_or_else(|e| e.into_inner());
    guard.record(path.to_path_buf(), stamp);
}

fn push_failure(samples: &mut Vec<String>, id: &str, msg: &str) {
    if samples.len() < MAX_FAILURE_SAMPLES {
        samples.push(format!("{id}: {msg}"));
    }
}

fn stamp_pair(stamp: (u64, SystemTime)) -> (u64, i64) {
    let nanos = stamp.1.duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
    (stamp.0, nanos)
}

fn next_tx_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    format!("tagtx-{nanos}-{}", SEQ.fetch_add(1, Ordering::Relaxed))
}
