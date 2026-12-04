use super::{RecentTagWrites, TagJobDone, TagJobMsg};
use crate::core_ops::ingest_into_db;
use orbis_db::OrbisDb;
use orbis_db::scanner::{read_track_from_path, throttle};
use orbis_db::tag_undo::{TagUndoPayload, TagUndoTrackOp};
use orbis_library::{TrackWriteOutcome, apply_tag_form_one, file_stamp, read_file_tag_snapshot};
use orbis_types::{FieldEdit, TagFieldId, TagFormPatch, TagPlan, TagTarget, Track};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const TAG_CHUNK: usize = 64;
const MAX_FAILURE_SAMPLES: usize = 10;

pub(super) fn run_write_job(
    job_id: u64,
    db: OrbisDb,
    recent: Arc<Mutex<RecentTagWrites>>,
    cancel: Arc<AtomicBool>,
    target: TagTarget,
    plan: TagPlan,
    label: String,
    tx: Sender<TagJobMsg>,
) {
    let TagPlan::Form(form) = plan;
    let total = db.count_tag_target(&target).unwrap_or(0);
    let (mut done, mut applied, mut failed) = (0_u64, 0_u64, 0_u64);
    let mut failures_sample = Vec::new();
    let mut undo_ops = Vec::new();
    let mut renames = RenameTracker::default();

    // Snapshot target IDs once upfront so mid-job renames of Album/Artist keys do not shift paginated offsets.
    let all_ids = resolve_all_ids(&db, &target, total as usize);
    for id_chunk in all_ids.chunks(TAG_CHUNK) {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let busy_since = Instant::now();
        let tracks = db.tracks(id_chunk).unwrap_or_default();
        let mut written = Vec::new();
        for tr in tracks {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            done += 1;
            match apply_tag_form_one(&tr, &form, false) {
                Ok(out) if !out.diffs.is_empty() => {
                    record_recent(&recent, &tr.audio_path, out.post_stamp);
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
            for (tr, out) in written {
                undo_ops.push(TagUndoTrackOp {
                    track_id: tr.id,
                    audio_path: tr.audio_path,
                    prev_fields: out.undo_fields.into_iter().map(|u| (u.field, u.before)).collect(),
                    post_stamp: out.post_stamp.map(stamp_pair),
                });
            }
        }
        let _ = tx.send(TagJobMsg::Chunk { done, total, failed, db_changed });
        thread::sleep(throttle(busy_since.elapsed()));
    }

    let renames = renames.resolve(&db);
    let tx_id = if undo_ops.is_empty() {
        None
    } else {
        let id = next_tx_id();
        let payload = TagUndoPayload { ops: undo_ops, renames: renames.clone() };
        let _ = db.record_tag_undo(&id, &label, applied, &payload);
        Some(id)
    };
    let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, tx_id, applied, failed, failures_sample, renames, ..Default::default() }));
}

pub(super) fn run_undo_job(job_id: u64, db: OrbisDb, recent: Arc<Mutex<RecentTagWrites>>, cancel: Arc<AtomicBool>, tx: Sender<TagJobMsg>) {
    let Ok(Some((summary, payload))) = db.pop_tag_undo() else {
        let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, ..Default::default() }));
        return;
    };
    let total = payload.ops.len() as u64;
    let (mut done, mut applied, mut failed) = (0_u64, 0_u64, 0_u64);
    let mut failures_sample = Vec::new();
    let mut renames = RenameTracker::default();

    for chunk in payload.ops.chunks(TAG_CHUNK) {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let busy_since = Instant::now();
        let ids: Vec<String> = chunk.iter().map(|o| o.track_id.clone()).collect();
        let rows: std::collections::HashMap<String, Track> = db.tracks(&ids).unwrap_or_default().into_iter().map(|t| (t.id.clone(), t)).collect();
        let mut written = Vec::new();
        for op in chunk {
            done += 1;
            let cur_stamp = file_stamp(&op.audio_path).ok().map(stamp_pair);
            if op.post_stamp.is_some() && cur_stamp != op.post_stamp {
                failed += 1;
                push_failure(&mut failures_sample, &op.track_id, "file changed on disk; skipped undo");
                continue;
            }
            let Some(tr) = rows.get(&op.track_id).cloned() else {
                failed += 1;
                push_failure(&mut failures_sample, &op.track_id, "track missing in catalog");
                continue;
            };
            let revert = build_revert_form(&op.prev_fields);
            match apply_tag_form_one(&tr, &revert, false) {
                Ok(out) => {
                    record_recent(&recent, &tr.audio_path, out.post_stamp);
                    renames.record(&tr);
                    applied += 1;
                    written.push((tr, out));
                }
                Err(e) => {
                    failed += 1;
                    push_failure(&mut failures_sample, &op.track_id, &e.to_string());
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

    let renames = renames.resolve(&db);
    let _ = tx.send(TagJobMsg::Done(TagJobDone { job_id, tx_id: Some(summary.tx_id), applied, failed, failures_sample, renames, ..Default::default() }));
}

fn resolve_all_ids(db: &OrbisDb, target: &TagTarget, expected: usize) -> Vec<String> {
    let mut ids = Vec::with_capacity(expected);
    let mut offset = 0;
    loop {
        let batch = db.resolve_tag_target_ids(target, 500, offset).unwrap_or_default();
        if batch.is_empty() {
            break;
        }
        offset += batch.len();
        ids.extend(batch);
    }
    ids
}

fn sync_written_chunk(db: &OrbisDb, written: &[(Track, TrackWriteOutcome)]) {
    let mut refreshed = Vec::with_capacity(written.len());
    let mut user_edits = Vec::with_capacity(written.len());
    for (old_tr, out) in written {
        let mut fresh = read_track_from_path(&old_tr.audio_path).unwrap_or_else(|| old_tr.clone());
        let touched: Vec<TagFieldId> = out.undo_fields.iter().map(|u| u.field).collect();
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
    let _ = ingest_into_db(db, &refreshed);
    let _ = db.mark_user_tag_edits(user_edits);
}

fn build_revert_form(prev: &[(TagFieldId, Option<String>)]) -> TagFormPatch {
    let mut form = TagFormPatch::default();
    for (f, val) in prev {
        match val {
            Some(v) => form.fields.insert(*f, FieldEdit::Set(v.clone())),
            None => form.fields.insert(*f, FieldEdit::Clear),
        };
    }
    form
}

fn record_recent(recent: &Arc<Mutex<RecentTagWrites>>, path: &std::path::Path, stamp: Option<(u64, SystemTime)>) {
    let mut guard = recent.lock().unwrap_or_else(|e| e.into_inner());
    guard.record(path.to_path_buf(), stamp);
}

#[derive(Default)]
struct RenameTracker {
    seen_albums: HashSet<String>,
    old_albums: Vec<(String, String)>,
    seen_artists: HashSet<String>,
    old_artists: Vec<(String, String)>,
    moved_ids: Vec<String>,
}

impl RenameTracker {
    fn record(&mut self, tr: &Track) {
        self.moved_ids.push(tr.id.clone());
        let ck = tr.cluster_key();
        if self.seen_albums.insert(ck.clone()) {
            self.old_albums.push((ck, tr.album.clone()));
        }
        let ak = orbis_types::catalog_keys::artist_key(&tr.artist);
        if self.seen_artists.insert(ak.clone()) {
            self.old_artists.push((ak, tr.artist.clone()));
        }
    }

    fn resolve(self, db: &OrbisDb) -> orbis_types::catalog_keys::Renames {
        if self.moved_ids.is_empty() {
            Default::default()
        } else {
            db.detect_full_renames(&self.old_albums, &self.old_artists, &self.moved_ids).unwrap_or_default()
        }
    }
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
