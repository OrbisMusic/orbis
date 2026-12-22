//! The durable queue of background metadata lookups: one row per album (or track without one) and per artist.

use crate::writer::{OrbisDb, WriteOp};
use crate::{OrbisStore, Result};
use orbis_types::Track;
use orbis_types::catalog_keys::artist_key;
use orbis_types::enrich::{EnrichCounts, EnrichJob, EnrichKind, EnrichOutcome};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// `due`: the Unix second a settled job may be tried again; for a pending one the negated millisecond it was queued,
/// so the index yields the newest first and every pending job is due.
pub(crate) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS enrich_jobs (kind INTEGER NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, genre TEXT NOT NULL, \
      state INTEGER NOT NULL, due INTEGER NOT NULL, tries INTEGER NOT NULL, PRIMARY KEY (kind, id)) WITHOUT ROWID; \
    CREATE INDEX IF NOT EXISTS idx_enrich_due ON enrich_jobs(state, due);";

const PENDING: i64 = 0;
const FAILED: i64 = 1;
const NO_MATCH: i64 = 2;
const DONE: i64 = 3;

const NO_MATCH_RETRY_SECS: i64 = 30 * 24 * 3_600;
/// Seconds before the next try after the first, second and every later failure.
const FAILED_RETRY_SECS: [i64; 3] = [60, 3_600, 24 * 3_600];

const BACKFILL_ROWS: i64 = 2_000;
/// `kv_state` key of the last `track_row` the backfill reached.
const BACKFILL_KEY: &str = "enrich:backfill";
/// `kv_state` key of the last album looked at by the pass that asks again for settled ones. A new key when lookups learn
/// to find more (2: karaoke times by word, songs under the names of downloads) makes every library ask once more.
const AGAIN_KEY: &str = "enrich:again:2";
/// Sorts after every album key: the pass is over, and albums added later were looked up the new way.
const AGAIN_DONE: &str = "\u{10FFFF}";
/// shortcut: an album of more tracks is looked up by its first ones, page the lookup when such albums matter.
const MAX_JOB_TRACKS: i64 = 500;

const NEXT_SQL: &str = "SELECT kind, id, name, genre, due, tries FROM enrich_jobs WHERE state = ?1 AND due <= ?2 ORDER BY due LIMIT ?3";

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn kind_code(kind: EnrichKind) -> i64 {
    match kind {
        EnrichKind::Album => 0,
        EnrichKind::Artist => 1,
    }
}

/// Queues a track's album and artist; `again` also re-queues ones already settled (the file is new or changed).
pub(crate) fn enqueue(conn: &Connection, cluster_key: &str, artist: &str, genre: &str, again: bool) -> Result<()> {
    let on_conflict = if again { "UPDATE SET state = 0, due = excluded.due, tries = 0" } else { "NOTHING" };
    let mut stmt = conn.prepare_cached(&format!(
        "INSERT INTO enrich_jobs (kind, id, name, genre, state, due, tries) VALUES (?1, ?2, ?3, ?4, 0, ?5, 0) ON CONFLICT DO {on_conflict}"
    ))?;
    let due = -now_ms();
    stmt.execute(params![kind_code(EnrichKind::Album), cluster_key, "", "", due])?;
    let key = artist_key(artist);
    if !matches!(key.as_str(), "unknown artist" | "various artists") {
        stmt.execute(params![kind_code(EnrichKind::Artist), key, artist.trim(), genre.trim(), due])?;
    }
    Ok(())
}

/// Records how `job` ended, unless it was queued anew while it ran.
pub(crate) fn settle(conn: &Connection, job: &EnrichJob, outcome: EnrichOutcome) -> Result<bool> {
    settle_at(conn, job, outcome, now_ms() / 1_000)
}

fn settle_at(conn: &Connection, job: &EnrichJob, outcome: EnrichOutcome, now: i64) -> Result<bool> {
    let (kind, id) = (kind_code(job.kind), &job.id);
    let (state, due, tries) = match outcome {
        EnrichOutcome::Gone => {
            return Ok(conn.prepare_cached("DELETE FROM enrich_jobs WHERE kind = ?1 AND id = ?2 AND due = ?3")?.execute(params![kind, id, job.due])? > 0);
        }
        EnrichOutcome::Done => (DONE, now, 0),
        EnrichOutcome::NoMatch => (NO_MATCH, now + NO_MATCH_RETRY_SECS, 0),
        EnrichOutcome::Failed => (FAILED, now + FAILED_RETRY_SECS[(job.tries as usize).min(FAILED_RETRY_SECS.len() - 1)], job.tries.saturating_add(1)),
    };
    let mut stmt = conn.prepare_cached("UPDATE enrich_jobs SET state = ?4, due = ?5, tries = ?6 WHERE kind = ?1 AND id = ?2 AND due = ?3")?;
    Ok(stmt.execute(params![kind, id, job.due, state, due, tries])? > 0)
}

fn job_row(r: &Row<'_>) -> rusqlite::Result<EnrichJob> {
    let kind = if r.get::<_, i64>(0)? == 0 { EnrichKind::Album } else { EnrichKind::Artist };
    Ok(EnrichJob { kind, id: r.get(1)?, name: r.get(2)?, genre: r.get(3)?, due: r.get(4)?, tries: r.get(5)? })
}

/// Up to `limit` due jobs: those of `first` in their order, then never tried (newest first), failed, unmatched.
fn next_jobs(conn: &Connection, first: &[(EnrichKind, String)], limit: usize, now: i64) -> Result<Vec<EnrichJob>> {
    let mut out: Vec<EnrichJob> = Vec::with_capacity(limit);
    let mut one = conn.prepare_cached("SELECT kind, id, name, genre, due, tries FROM enrich_jobs WHERE kind = ?1 AND id = ?2 AND state != ?3 AND due <= ?4")?;
    for (kind, id) in first {
        out.extend(one.query_row(params![kind_code(*kind), id, DONE, now], job_row).optional()?);
    }
    let mut next = conn.prepare_cached(NEXT_SQL)?;
    for state in [PENDING, FAILED, NO_MATCH] {
        if out.len() >= limit {
            break;
        }
        for job in next.query_map(params![state, now, limit as i64], job_row)? {
            let job = job?;
            if !out.iter().any(|j| j.kind == job.kind && j.id == job.id) {
                out.push(job);
            }
        }
    }
    out.truncate(limit);
    Ok(out)
}

/// One batch of the pass that queues settled albums anew; `false` at the end.
fn ask_again(conn: &mut Connection) -> Result<bool> {
    let tx = conn.transaction()?;
    let after: String = tx.query_row("SELECT val FROM kv_state WHERE key = ?1", [AGAIN_KEY], |r| r.get(0)).optional()?.unwrap_or_default();
    if after == AGAIN_DONE {
        return Ok(false);
    }
    let album = kind_code(EnrichKind::Album);
    let last: Option<String> = tx.query_row(
        "SELECT MAX(id) FROM (SELECT id FROM enrich_jobs WHERE kind = ?1 AND id > ?2 ORDER BY id LIMIT ?3)",
        params![album, after, BACKFILL_ROWS],
        |r| r.get(0),
    )?;
    if let Some(last) = &last {
        tx.execute(
            "UPDATE enrich_jobs SET state = 0, due = ?4, tries = 0 WHERE kind = ?1 AND id > ?2 AND id <= ?3 AND state IN (2, 3)",
            params![album, after, last, -now_ms()],
        )?;
    }
    tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)", params![AGAIN_KEY, last.as_deref().unwrap_or(AGAIN_DONE)])?;
    tx.commit()?;
    Ok(last.is_some())
}

/// One batch of the first-time pass that queues the tracks imported before the queue existed; `false` at the end.
pub(crate) fn backfill(conn: &mut Connection) -> Result<bool> {
    if ask_again(conn)? {
        return Ok(true);
    }
    let tx = conn.transaction()?;
    let after: i64 = tx.query_row("SELECT CAST(val AS INTEGER) FROM kv_state WHERE key = ?1", [BACKFILL_KEY], |r| r.get(0)).optional()?.unwrap_or(0);
    let rows: Vec<(i64, String, String, String)> = tx
        .prepare_cached("SELECT track_row, cluster_key, artist, genre FROM tracks WHERE track_row > ?1 ORDER BY track_row LIMIT ?2")?
        .query_map(params![after, BACKFILL_ROWS], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let Some(last) = rows.last().map(|r| r.0) else { return Ok(false) };
    for (_, cluster_key, artist, genre) in &rows {
        if !cluster_key.is_empty() {
            enqueue(&tx, cluster_key, artist, genre, false)?;
        }
    }
    tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)", params![BACKFILL_KEY, last.to_string()])?;
    tx.commit()?;
    Ok(true)
}

impl OrbisDb {
    /// Queues every track the queue has not seen, a batch per write at the scan's CPU share. Run it on a background thread.
    pub fn backfill_enrich_jobs(&self) -> Result<()> {
        loop {
            let started = Instant::now();
            if !self.send_op(WriteOp::BackfillEnrich)? {
                return Ok(());
            }
            std::thread::sleep(crate::scanner::throttle(started.elapsed()));
        }
    }
}

impl OrbisStore {
    pub fn enrich_jobs(&self, first: &[(EnrichKind, String)], limit: usize) -> Result<Vec<EnrichJob>> {
        next_jobs(&self.conn, first, limit, now_ms() / 1_000)
    }

    /// The tracks of one album job with the tags' own values: a lookup never starts from what an earlier one displayed.
    pub fn enrich_tracks(&self, cluster_key: &str) -> Result<Vec<Track>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cover_path, audio_path \
             FROM tracks WHERE cluster_key = ?1 AND scan_order IS NOT NULL LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![cluster_key, MAX_JOB_TRACKS], |r| {
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                album: r.get(2)?,
                artist: r.get(3)?,
                genre: r.get(4)?,
                duration: r.get(5)?,
                sample_rate: r.get(6)?,
                bit_depth: r.get(7)?,
                format: r.get(8)?,
                is_lossy: r.get(9)?,
                is_dsd: r.get(10)?,
                wave: Vec::new(),
                cover_path: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
                audio_path: PathBuf::from(r.get::<_, String>(12)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn enrich_counts(&self) -> Result<EnrichCounts> {
        let mut out = EnrichCounts::default();
        let mut stmt = self.conn.prepare_cached("SELECT state, COUNT(*) FROM enrich_jobs GROUP BY state")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as u64)))? {
            let (state, n) = row?;
            *(if matches!(state, PENDING | FAILED) { &mut out.left } else { &mut out.finished }) += n;
        }
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "enrich_jobs/tests.rs"]
mod tests;
