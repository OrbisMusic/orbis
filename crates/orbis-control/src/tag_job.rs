mod apply;
mod plan_exec;
mod worker;

use crate::core_bus::OrbisCore;
use orbis_types::{CoreEvent, OrbisResponse, PREVIEW_DIFF_CAP, PREVIEW_SCAN_CAP, TagPlan, TagPlanPreviewResult, TagTarget};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const INDEX_SYNC_EVERY: Duration = Duration::from_secs(5);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// Longer than the watcher poll (15 s) plus its backlog, or the job's own writes come back as outside retags.
const RECENT_WRITE_TTL: Duration = Duration::from_secs(45);
const RECENT_WRITE_CAP: usize = 2048;

#[derive(Default)]
pub(crate) struct RecentTagWrites {
    entries: HashMap<PathBuf, (Option<(u64, SystemTime)>, Instant)>,
}

impl RecentTagWrites {
    pub(crate) fn record(&mut self, path: PathBuf, stamp: Option<(u64, SystemTime)>) {
        let now = Instant::now();
        if self.entries.len() >= RECENT_WRITE_CAP {
            self.entries.retain(|_, (_, at)| now.duration_since(*at) < RECENT_WRITE_TTL);
            if self.entries.len() >= RECENT_WRITE_CAP {
                self.entries.clear();
            }
        }
        self.entries.insert(path, (stamp, now));
    }

    pub(crate) fn matches_recent(&mut self, path: &Path, current_stamp: Option<(u64, SystemTime)>) -> bool {
        let now = Instant::now();
        let Some((recorded, at)) = self.entries.get(path) else {
            return false;
        };
        if now.duration_since(*at) >= RECENT_WRITE_TTL {
            self.entries.remove(path);
            return false;
        }
        recorded.is_some() && *recorded == current_stamp
    }
}

pub(crate) enum TagJobMsg {
    Chunk { done: u64, total: u64, failed: u64, db_changed: bool },
    Done(TagJobDone),
}

#[derive(Default)]
pub(crate) struct TagJobDone {
    pub job_id: u64,
    pub tx_id: Option<String>,
    pub applied: u64,
    pub failed: u64,
    pub failures_sample: Vec<String>,
    pub touched_cover_paths: Vec<PathBuf>,
    pub renames: orbis_types::catalog_keys::Renames,
}

pub(crate) struct TagJob {
    pub job_id: u64,
    pub cancel: Arc<AtomicBool>,
    rx: Receiver<TagJobMsg>,
    done: bool,
    index_behind: bool,
    index_synced: Instant,
    last_progress_emit: Instant,
}

impl OrbisCore {
    pub(crate) fn is_recent_tag_write(&self, path: &Path) -> bool {
        let stamp = orbis_library::file_stamp(path).ok();
        let mut guard = self.background.recent_tag_writes.lock().unwrap_or_else(|e| e.into_inner());
        guard.matches_recent(path, stamp)
    }

    pub(crate) fn handle_preview_tag_plan(&self, target: &TagTarget, plan: &TagPlan) -> OrbisResponse {
        let Ok(total) = self.db.count_tag_target(target) else {
            return OrbisResponse::Error { code: "tag_preview_failed".into(), message: "Could not count target tracks".into() };
        };
        let limit = (total as usize).min(PREVIEW_SCAN_CAP);
        let ids: Vec<String> = self.db.resolve_tag_target_ids(target, 0, limit).unwrap_or_default().into_iter().map(|(_, id)| id).collect();
        let tracks = if ids.is_empty() { Vec::new() } else { self.db.tracks(&ids).unwrap_or_default() };

        let mut auto_ctx = plan_exec::AutoNumberCtx::from_tracks(&tracks, plan);
        let mut out = TagPlanPreviewResult { truncated: total > PREVIEW_SCAN_CAP as u64, ..Default::default() };
        for tr in tracks {
            if orbis_library::file_writable_reason(&tr.audio_path, &tr.format).is_some() {
                out.readonly_skipped += 1;
                continue;
            }
            match plan_exec::preview_plan_one(&tr, plan, &mut auto_ctx) {
                Ok(diffs) if !diffs.is_empty() => {
                    out.affected_tracks += 1;
                    for diff in diffs {
                        if out.diffs.len() < PREVIEW_DIFF_CAP {
                            out.diffs.push(diff);
                        } else {
                            out.truncated = true;
                            break;
                        }
                    }
                }
                Ok(_) => {}
                Err(e @ orbis_library::Error::InvalidFieldValue(..)) => {
                    return OrbisResponse::Error { code: "invalid_tag_value".into(), message: e.to_string() };
                }
                Err(_) => {}
            }
        }
        OrbisResponse::TagPlanPreview(out)
    }

    pub(crate) fn handle_start_tag_job(&mut self, target: TagTarget, plan: TagPlan, label: String) -> OrbisResponse {
        if self.background.tag_job.is_some() {
            return OrbisResponse::Error { code: "tag_job_busy".into(), message: "A tag job is already running".into() };
        }
        let job_id = self.next_tag_job_id();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let db = self.db.clone();
        let recent = Arc::clone(&self.background.recent_tag_writes);
        let cancel_w = Arc::clone(&cancel);
        let Ok(_) = thread::Builder::new().name("orbis-tag-writer".into()).spawn(move || {
            orbis_analysis::set_utility_qos();
            worker::run_write_job(job_id, db, recent, cancel_w, worker::WriteJobSpec { target, plan, label }, tx);
        }) else {
            return OrbisResponse::Error { code: "tag_spawn_failed".into(), message: "Could not start tag writer".into() };
        };
        self.background.tag_job = Some(new_tag_job(job_id, cancel, rx));
        OrbisResponse::TagJobStarted { job_id }
    }

    pub(crate) fn handle_cancel_tag_job(&self, job_id: u64) -> OrbisResponse {
        if let Some(job) = &self.background.tag_job
            && job.job_id == job_id
        {
            job.cancel.store(true, Ordering::Release);
        }
        OrbisResponse::Ok { message: "cancellation requested".into() }
    }

    pub(crate) fn handle_undo_tag_transaction(&mut self, tx_id: String) -> OrbisResponse {
        if self.background.tag_job.is_some() {
            return OrbisResponse::Error { code: "tag_job_busy".into(), message: "A tag job is already running".into() };
        }
        let Some(latest) = self.db.load_latest_tag_undo() else {
            return OrbisResponse::Error { code: "no_undo".into(), message: "No tag edit to undo".into() };
        };
        if !tx_id.is_empty() && tx_id != latest.tx_id {
            return OrbisResponse::Error { code: "stale_undo".into(), message: "Only the most recent tag transaction can be undone".into() };
        }
        let job_id = self.next_tag_job_id();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let db = self.db.clone();
        let recent = Arc::clone(&self.background.recent_tag_writes);
        let cancel_w = Arc::clone(&cancel);
        let Ok(_) = thread::Builder::new().name("orbis-tag-writer".into()).spawn(move || {
            orbis_analysis::set_utility_qos();
            worker::run_undo_job(job_id, db, recent, cancel_w, tx);
        }) else {
            return OrbisResponse::Error { code: "tag_spawn_failed".into(), message: "Could not start tag undo writer".into() };
        };
        self.background.tag_job = Some(new_tag_job(job_id, cancel, rx));
        OrbisResponse::TagJobStarted { job_id }
    }

    fn next_tag_job_id(&mut self) -> u64 {
        self.background.next_tag_job_id += 1;
        self.background.next_tag_job_id
    }

    pub(crate) fn poll_tag_job(&mut self) {
        let Some(job) = self.background.tag_job.as_mut() else { return };
        let (mut latest_progress, mut done_msg, mut db_dirty) = (None, None, false);
        loop {
            match job.rx.try_recv() {
                Ok(TagJobMsg::Chunk { done, total, failed, db_changed }) => {
                    latest_progress = Some((job.job_id, done, total, failed));
                    db_dirty |= db_changed;
                    job.index_behind |= db_changed;
                }
                Ok(TagJobMsg::Done(d)) => {
                    job.done = true;
                    done_msg = Some(d);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    job.done = true;
                    break;
                }
            }
        }
        let emit_progress = latest_progress.is_some() && job.last_progress_emit.elapsed() >= PROGRESS_INTERVAL;
        if emit_progress {
            job.last_progress_emit = Instant::now();
        }
        let need_index_sync = job.index_behind && (job.done || job.index_synced.elapsed() >= INDEX_SYNC_EVERY);
        let finished = job.done;
        if need_index_sync {
            job.index_behind = false;
            job.index_synced = Instant::now();
        }
        if db_dirty {
            self.forget_cached_tracks();
            self.emit(CoreEvent::LibraryUpdated { track_count: self.library_len });
        }
        if emit_progress && let Some((job_id, done, total, failed)) = latest_progress {
            self.emit(CoreEvent::TagJobProgress { job_id, done, total, failed });
        }
        if need_index_sync {
            self.search.catch_up(&self.db);
        }
        if finished {
            self.background.tag_job = None;
            if let Some(d) = done_msg {
                self.emit(CoreEvent::TagJobFinished {
                    job_id: d.job_id,
                    tx_id: d.tx_id,
                    applied: d.applied,
                    failed: d.failed,
                    failures_sample: d.failures_sample,
                    touched_cover_paths: d.touched_cover_paths,
                    renames: d.renames,
                });
                if d.applied > 0 {
                    self.emit_state_and_ledger();
                }
            }
        }
    }
}

fn new_tag_job(job_id: u64, cancel: Arc<AtomicBool>, rx: Receiver<TagJobMsg>) -> TagJob {
    let now = Instant::now();
    TagJob { job_id, cancel, rx, done: false, index_behind: false, index_synced: now, last_progress_emit: now - PROGRESS_INTERVAL }
}
