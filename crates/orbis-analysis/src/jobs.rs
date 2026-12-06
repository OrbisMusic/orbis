//! The analysis worker's job sources: direct tracks, the urgent list and the catalog backfill.

use orbis_db::OrbisDb;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

const BACKFILL_BATCH: usize = 256;

pub(crate) enum Job {
    Track(String, PathBuf),
    Backfill,
    /// Only wakes the worker so it looks at the urgent list.
    Wake,
}

/// Playing track and the ones right behind it: analysed ahead of every other job.
pub(crate) type Urgent = Mutex<VecDeque<(String, PathBuf)>>;

pub(crate) fn sleep_interruptible(total: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + total;
    while !stop.load(Ordering::Relaxed) {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        thread::sleep(rem.min(Duration::from_millis(50)));
    }
}

/// Starts a backfill over the catalog, or stretches a running one to the rows added since it began.
pub(crate) fn start_backfill_cursor(db: &OrbisDb, cursor: &mut Option<(i64, i64)>) {
    if let Ok(max) = db.max_track_rowid()
        && max > 0
    {
        *cursor = Some(cursor.map_or((0, max), |(after, _)| (after, max)));
    }
}

pub(crate) fn next_job(
    rx: &Receiver<Job>,
    urgent: &Urgent,
    db: &OrbisDb,
    cursor: &mut Option<(i64, i64)>,
    buf: &mut VecDeque<(String, PathBuf)>,
) -> Option<(String, PathBuf)> {
    loop {
        // Popped one at a time (lock released before the DB read); already-analysed tracks are dropped here, off the core thread.
        let next = urgent.lock().ok().and_then(|mut u| u.pop_front());
        if let Some((id, path)) = next {
            if !db.analysis_settled(crate::EMBEDDING_DIM, &id) {
                return Some((id, path));
            }
            continue;
        }
        match rx.try_recv() {
            Ok(Job::Track(id, path)) => return Some((id, path)),
            Ok(Job::Backfill) => start_backfill_cursor(db, cursor),
            Ok(Job::Wake) => {}
            Err(_) => {
                if let Some(item) = buf.pop_front() {
                    return Some(item);
                }
                if let Some((after, max)) = *cursor {
                    if after >= max {
                        *cursor = None;
                    } else {
                        match db.pending_analysis_after(crate::EMBEDDING_DIM, after, BACKFILL_BATCH) {
                            Ok(rows) if !rows.is_empty() => {
                                *cursor = rows.last().map(|(r, ..)| (*r, max));
                                buf.extend(rows.into_iter().map(|(_, id, path)| (id, path)));
                                continue;
                            }
                            Ok(_) => {
                                let next_after = after.saturating_add(orbis_db::ANALYSIS_WINDOW);
                                *cursor = (next_after < max).then_some((next_after, max));
                                continue;
                            }
                            Err(_) => *cursor = None,
                        }
                    }
                }
                match rx.recv() {
                    Ok(Job::Track(id, path)) => return Some((id, path)),
                    Ok(Job::Backfill) => start_backfill_cursor(db, cursor),
                    Ok(Job::Wake) => {}
                    Err(_) => return None,
                }
            }
        }
    }
}
