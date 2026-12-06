use super::{QueueEntry, QueueModel};
use crate::Result;
use orbis_types::library_query::LibraryQuery;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params, params_from_iter};
use std::borrow::Borrow;
use std::sync::Mutex;

pub(crate) const SAVE_BATCH: usize = 5_000;

/// Persists a `QueueModel`. Only one saver at a time (the core); `save` never blocks other writers for longer than one batch.
pub struct QueueStore;

impl QueueStore {
    pub fn save(conn: &Connection, model: &QueueModel, slot: u64) -> Result<()> {
        Self::save_batched(conn, model, slot, SAVE_BATCH)
    }

    /// Fills the `_next` shadow tables in `batch`-row transactions, then swaps them in with renames in one short IMMEDIATE
    /// transaction; the old rows are dropped after it.
    pub(super) fn save_batched(conn: &Connection, model: &QueueModel, slot: u64, batch: usize) -> Result<()> {
        // Single-saver contract: two savers could swap in each other's half-written shadow tables.
        static SAVE: Mutex<()> = Mutex::new(());
        let _one = SAVE.lock().unwrap_or_else(|e| e.into_inner());
        let mut save = QueueSave::new(model, slot, batch);
        while !save.step(conn)? {}
        Ok(())
    }

    /// The last saved queue and slot, or None when nothing was saved. Undo is not persisted; `rev` starts at 0.
    pub fn load(conn: &Connection) -> Result<Option<(QueueModel, u64)>> {
        let meta = |key: &str| -> Result<Option<i64>> {
            Ok(conn.prepare_cached("SELECT val FROM queue_state WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()?)
        };
        let Some(slot) = meta("slot")? else { return Ok(None) };
        let shuffled = meta("shuffled")?.unwrap_or(0) != 0;
        let mut stmt = conn.prepare("SELECT track_row, dur FROM queue_rows ORDER BY pos")?;
        let queue: Vec<QueueEntry> =
            stmt.query_map([], |r| Ok(QueueEntry { row: r.get(0)?, dur: r.get::<_, f64>(1)? as f32 }))?.collect::<rusqlite::Result<_>>()?;
        let mut stmt = conn.prepare("SELECT track_row FROM queue_base_rows ORDER BY pos")?;
        let base: Vec<i64> = stmt.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(Some((QueueModel { queue, base, shuffled, undo: None, rev: 0, remaining: Default::default() }, slot.max(0) as u64)))
    }

    /// Only the slot moved (a track change): no need to rewrite the rows.
    pub fn save_slot(conn: &Connection, slot: u64) -> Result<()> {
        conn.execute(
            "INSERT INTO queue_state(key, val) VALUES ('slot', ?1) ON CONFLICT(key) DO UPDATE SET val = excluded.val",
            params![i64::try_from(slot).unwrap_or(i64::MAX)],
        )?;
        Ok(())
    }

    /// The query's rows with durations, in its order, keeping those whose id `keep` accepts: what Play freezes into the
    /// queue (pass it to `QueueModel::replace`).
    pub fn fill_from_query(conn: &Connection, q: &LibraryQuery, mut keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
        let (fw, args) = crate::library_query::from_where(q);
        let sql = format!("SELECT tracks.id, tracks.rowid, COALESCE(tracks.duration, 0.0){fw}{}", crate::library_query::order_by(q));
        let mut stmt = conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(params_from_iter(args))?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            if keep(crate::library_query::text0(r)?) {
                out.push(QueueEntry { row: r.get(1)?, dur: r.get::<_, f64>(2)? as f32 });
            }
        }
        Ok(out)
    }

    /// `(id, row, duration)` for each of `ids` that has a catalog row, in the order of `ids` (duplicates kept).
    pub fn rows_for_ids(conn: &Connection, ids: &[String]) -> Result<Vec<(String, i64, f32)>> {
        let mut stmt = conn.prepare_cached(
            "SELECT tracks.id, tracks.rowid, COALESCE(tracks.duration, 0.0) FROM json_each(?1) AS j JOIN tracks ON tracks.id = j.value ORDER BY j.key",
        )?;
        let found = stmt.query_map([serde_json::to_string(ids)?], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, f64>(2)? as f32)))?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// The id of each of `rows`, aligned with it: "" for a row that left the catalog.
    pub fn ids_for_rows(conn: &Connection, rows: &[i64]) -> Result<Vec<String>> {
        let mut stmt = conn.prepare_cached("SELECT tracks.id FROM json_each(?1) AS j LEFT JOIN tracks ON tracks.rowid = j.value ORDER BY j.key")?;
        let ids = stmt.query_map([serde_json::to_string(rows)?], |r| Ok(r.get::<_, Option<String>>(0)?.unwrap_or_default()))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }
}

/// A queue save run one step at a time: the shadow tables, then one batch of rows per step, then the swap. The writer
/// runs other writes between steps, so a million-row save never holds it for longer than one batch.
pub(crate) struct QueueSave<M> {
    model: M,
    /// Written by the swap; a slot-only save that arrives meanwhile moves it here.
    pub(crate) slot: u64,
    batch: usize,
    /// Rows written so far: the queue's, then the base's.
    written: usize,
    started: bool,
}

impl<M: Borrow<QueueModel>> QueueSave<M> {
    pub(crate) fn new(model: M, slot: u64, batch: usize) -> Self {
        Self { model, slot, batch: batch.max(1), written: 0, started: false }
    }

    /// Writes the next step; true once the new queue is swapped in.
    pub(crate) fn step(&mut self, conn: &Connection) -> Result<bool> {
        if !self.started {
            conn.execute_batch(
                "DROP TABLE IF EXISTS queue_rows_next; DROP TABLE IF EXISTS queue_base_rows_next; \
                 CREATE TABLE queue_rows_next(pos INTEGER PRIMARY KEY, track_row INTEGER NOT NULL, dur REAL NOT NULL); \
                 CREATE TABLE queue_base_rows_next(pos INTEGER PRIMARY KEY, track_row INTEGER NOT NULL);",
            )?;
            self.started = true;
            return Ok(false);
        }
        let model = self.model.borrow();
        let (queued, based) = (model.queue.len(), model.base.len());
        if self.written < queued {
            let end = (self.written + self.batch).min(queued);
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            let mut ins = tx.prepare_cached("INSERT INTO queue_rows_next(pos, track_row, dur) VALUES (?1, ?2, ?3)")?;
            for (pos, e) in model.queue.iter().enumerate().take(end).skip(self.written) {
                ins.execute(params![pos as i64, e.row, f64::from(e.dur)])?;
            }
            drop(ins);
            tx.commit()?;
            self.written = end;
            return Ok(false);
        }
        if self.written < queued + based {
            let (start, end) = (self.written - queued, (self.written - queued + self.batch).min(based));
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            let mut ins = tx.prepare_cached("INSERT INTO queue_base_rows_next(pos, track_row) VALUES (?1, ?2)")?;
            for (pos, row) in model.base.iter().enumerate().take(end).skip(start) {
                ins.execute(params![pos as i64, row])?;
            }
            drop(ins);
            tx.commit()?;
            self.written = queued + end;
            return Ok(false);
        }
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "DROP TABLE IF EXISTS queue_rows_old; DROP TABLE IF EXISTS queue_base_rows_old; \
             ALTER TABLE queue_rows RENAME TO queue_rows_old; ALTER TABLE queue_rows_next RENAME TO queue_rows; \
             ALTER TABLE queue_base_rows RENAME TO queue_base_rows_old; ALTER TABLE queue_base_rows_next RENAME TO queue_base_rows;",
        )?;
        let mut meta = tx.prepare_cached("INSERT INTO queue_state(key, val) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET val = excluded.val")?;
        meta.execute(params!["slot", i64::try_from(self.slot).unwrap_or(i64::MAX)])?;
        meta.execute(params!["shuffled", i64::from(model.shuffled)])?;
        drop(meta);
        tx.commit()?;
        conn.execute_batch("DROP TABLE queue_rows_old; DROP TABLE queue_base_rows_old;")?;
        Ok(true)
    }
}
