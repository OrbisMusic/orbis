//! The play queue held in memory (`QueueModel`, today's Vec rules, a million entries) and persisted by `QueueStore`.

use anyhow::Result;
use orbis_types::catalog_keys::build_shuffled_queue;
use orbis_types::library_query::LibraryQuery;
use orbis_types::queue_rules::{dedupe_upcoming, reorder_slot, retain_queued};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params, params_from_iter};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// One queued track. Equality and hashing use the id only (`dedupe_upcoming` keys on it); `dur` follows from the id.
#[derive(Debug, Clone)]
pub struct QueueEntry {
    pub id: Arc<str>,
    pub dur: f32,
}

impl QueueEntry {
    pub fn new(id: impl Into<Arc<str>>, dur: f32) -> Self {
        Self { id: id.into(), dur }
    }
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for QueueEntry {}

impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state)
    }
}

impl AsRef<str> for QueueEntry {
    fn as_ref(&self) -> &str {
        &self.id
    }
}

const WINDOW_CAP: u64 = 500;
const SAVE_BATCH: usize = 5_000;

type Undo = (Vec<QueueEntry>, Vec<Arc<str>>, u64);

#[derive(Debug, Default)]
pub struct QueueModel {
    queue: Vec<QueueEntry>,
    base: Vec<Arc<str>>,
    shuffled: bool,
    undo: Option<Undo>,
    rev: u64,
}

impl QueueModel {
    /// What `QueueStore::save` reads (orders, shuffle flag, rev) without the undo copy, to hand to a saver thread.
    pub fn persist_copy(&self) -> Self {
        Self { queue: self.queue.clone(), base: self.base.clone(), shuffled: self.shuffled, undo: None, rev: self.rev }
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    pub fn shuffled(&self) -> bool {
        self.shuffled
    }

    #[allow(clippy::len_without_is_empty)] // callers compare positions against it
    pub fn len(&self) -> u64 {
        self.queue.len() as u64
    }

    pub fn id_at(&self, pos: u64) -> Option<&str> {
        self.queue.get(at(pos)).map(|e| &*e.id)
    }

    /// At most 500 entries from `start`.
    pub fn window(&self, start: u64, limit: u64) -> &[QueueEntry] {
        let s = at(start).min(self.queue.len());
        let n = at(limit.min(WINDOW_CAP)).min(self.queue.len() - s);
        &self.queue[s..s + n]
    }

    pub fn position_of(&self, id: &str) -> Option<u64> {
        self.queue.iter().position(|e| &*e.id == id).map(|p| p as u64)
    }

    pub fn base_position_of(&self, id: &str) -> Option<u64> {
        self.base.iter().position(|x| &**x == id).map(|p| p as u64)
    }

    /// Seconds of the entries after `slot`.
    pub fn remaining_secs(&self, slot: u64) -> f64 {
        self.queue.iter().skip(at(slot).saturating_add(1)).map(|e| f64::from(e.dur)).sum()
    }

    /// `start_queue`: `base = entries`; the queue is `entries`, or `build_shuffled_queue(entries, anchor, seed)` with shuffle
    /// on. No entries is a no-op that returns false, as `start_queue` returns early.
    pub fn replace(&mut self, entries: Vec<QueueEntry>, shuffle: Option<(u64, u64)>) -> bool {
        if entries.is_empty() {
            return false;
        }
        self.base = entries.iter().map(|e| e.id.clone()).collect();
        self.queue = match shuffle {
            Some((anchor, seed)) => build_shuffled_queue(&entries, at(anchor), seed),
            None => entries,
        };
        self.shuffled = shuffle.is_some();
        self.bump();
        true
    }

    /// Shuffle on: `anchor_id`'s first base position (0 if absent) leads, the rest is shuffled.
    pub fn reshuffle(&mut self, anchor_id: Option<&str>, seed: u64) {
        let anchor = anchor_id.and_then(|a| self.base.iter().position(|id| &**id == a)).unwrap_or(0);
        self.queue = self.with_durations(build_shuffled_queue(&self.base, anchor, seed));
        self.shuffled = true;
        self.bump();
    }

    /// Shuffle off: the queue becomes the base order.
    pub fn unshuffle(&mut self) {
        self.queue = self.with_durations(self.base.clone());
        self.shuffled = false;
        self.bump();
    }

    /// Pushes to the end of both orders.
    pub fn append(&mut self, entries: Vec<QueueEntry>) {
        if entries.is_empty() {
            return;
        }
        self.base.extend(entries.iter().map(|e| e.id.clone()));
        self.queue.extend(entries);
        self.bump();
    }

    /// `play_track_next` on a non-empty queue (an empty one is the caller's `replace`): queue position `slot + 1`; in base
    /// right after the current id's first position, else at the end.
    pub fn insert_next(&mut self, entry: QueueEntry, slot: u64) {
        let target = at(slot).saturating_add(1).min(self.queue.len());
        let id = entry.id.clone();
        self.queue.insert(target, entry);
        match self.queue.get(at(slot)).and_then(|cur| self.base.iter().position(|x| *x == cur.id)) {
            Some(bp) => self.base.insert(bp + 1, id),
            None => self.base.push(id),
        }
        self.bump();
    }

    /// The caller guarantees both positions are after the current slot, so the slot does not move.
    pub fn move_row(&mut self, from: u64, to: u64) {
        let mut slot = 0;
        if reorder_slot(&mut self.queue, &mut slot, at(from), at(to)) {
            self.sync_base();
        }
    }

    /// `play_slot_next`: a history row is copied to `slot + 1`, a later row is moved there. The slot does not move.
    pub fn copy_or_move_next(&mut self, idx: u64, slot: u64) {
        let (idx, slot) = (at(idx), at(slot));
        if idx >= self.queue.len() || idx == slot {
            return;
        }
        let target = (slot + 1).min(self.queue.len());
        if idx < slot {
            let e = self.queue[idx].clone();
            self.queue.insert(target, e);
        } else {
            let last = self.queue.len() - 1;
            let mut s = slot;
            reorder_slot(&mut self.queue, &mut s, idx, target.min(last));
        }
        self.sync_base();
    }

    /// Positions refer to the queue before the call; out-of-range ones are ignored. The caller fixes the slot
    /// (`remove_slot` per position, highest first).
    pub fn remove_rows(&mut self, positions: &[u64]) {
        let mut gone: Vec<usize> = positions.iter().map(|&p| at(p)).filter(|&p| p < self.queue.len()).collect();
        if gone.is_empty() {
            return;
        }
        gone.sort_unstable();
        let mut i = 0;
        self.queue.retain(|_| {
            i += 1;
            gone.binary_search(&(i - 1)).is_err()
        });
        self.sync_base();
    }

    /// `clear_upcoming`.
    pub fn truncate_after(&mut self, slot: u64) {
        if self.queue.len() <= at(slot).saturating_add(1) {
            return;
        }
        self.queue.truncate(at(slot) + 1);
        self.sync_base();
    }

    /// `clear_history`; the caller then sets the slot to 0.
    pub fn drop_before(&mut self, slot: u64) {
        if slot == 0 || self.queue.is_empty() {
            return;
        }
        self.queue.drain(0..at(slot).min(self.queue.len()));
        self.sync_base();
    }

    /// Keeps the first copy of each id within `slot..`. Saves the undo itself, only when it removed something, so a no-op
    /// dedupe keeps the earlier undo (today's `dedupe_queue_upcoming`).
    pub fn dedupe_from(&mut self, slot: u64) -> bool {
        let before = (self.queue.clone(), self.base.clone());
        if dedupe_upcoming(&mut self.queue, at(slot)) == 0 {
            return false;
        }
        self.undo = Some((before.0, before.1, slot));
        self.sync_base();
        true
    }

    /// `clear_all`.
    pub fn clear(&mut self) {
        if self.queue.is_empty() && self.base.is_empty() {
            return;
        }
        self.queue.clear();
        self.base.clear();
        self.bump();
    }

    /// Library removal: drops the ids from both orders and returns the removed queue positions (ascending, as they were
    /// before the call) so the caller can fix the slot.
    pub fn remove_ids(&mut self, ids: &HashSet<String>) -> Vec<u64> {
        let removed: Vec<u64> =
            self.queue.iter().enumerate().filter(|(_, e)| ids.contains(&*e.id)).map(|(i, _)| i as u64).collect();
        let base_len = self.base.len();
        self.queue.retain(|e| !ids.contains(&*e.id));
        self.base.retain(|id| !ids.contains(&**id));
        if !removed.is_empty() || self.base.len() != base_len {
            self.bump();
        }
        removed
    }

    /// One undo level, in memory only (as today).
    pub fn save_undo(&mut self, slot: u64) {
        self.undo = Some((self.queue.clone(), self.base.clone(), slot));
    }

    /// Restores the saved orders and returns the saved slot, clamped like today's `undo_queue_change`.
    pub fn undo(&mut self) -> Option<u64> {
        let (queue, base, slot) = self.undo.take()?;
        self.queue = queue;
        self.base = base;
        self.bump();
        Some(slot.min(self.len().saturating_sub(1)))
    }

    /// Today's `sync_base_queue` after an edit: shuffle on drops base ids gone from the queue, off copies the queue.
    fn sync_base(&mut self) {
        let ids: Vec<Arc<str>> = self.queue.iter().map(|e| e.id.clone()).collect();
        if self.shuffled { retain_queued(&mut self.base, &ids) } else { self.base = ids }
        self.bump();
    }

    fn with_durations(&self, ids: Vec<Arc<str>>) -> Vec<QueueEntry> {
        let durs: HashMap<&str, f32> = self.queue.iter().map(|e| (&*e.id, e.dur)).collect();
        ids.into_iter().map(|id| QueueEntry { dur: durs.get(&*id).copied().unwrap_or(0.0), id }).collect()
    }

    fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }
}

fn at(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// Persists a `QueueModel`. Only one saver at a time (the core); `save` never blocks other writers for longer than one batch.
pub struct QueueStore;

impl QueueStore {
    pub fn save(conn: &Connection, model: &QueueModel, slot: u64) -> Result<()> {
        Self::save_batched(conn, model, slot, SAVE_BATCH)
    }

    /// Fills the `_next` shadow tables in `batch`-row transactions, then swaps them in with renames in one short IMMEDIATE
    /// transaction; the old rows are dropped after it.
    fn save_batched(conn: &Connection, model: &QueueModel, slot: u64, batch: usize) -> Result<()> {
        // Single-saver contract: two savers could swap in each other's half-written shadow tables.
        static SAVE: Mutex<()> = Mutex::new(());
        let _one = SAVE.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute_batch(
            "DROP TABLE IF EXISTS queue_items_next; DROP TABLE IF EXISTS queue_base_next; \
             CREATE TABLE queue_items_next(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL, dur REAL NOT NULL); \
             CREATE TABLE queue_base_next(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL);",
        )?;
        let batch = batch.max(1);
        for (n, chunk) in model.queue.chunks(batch).enumerate() {
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            let mut ins = tx.prepare_cached("INSERT INTO queue_items_next(pos, track_id, dur) VALUES (?1, ?2, ?3)")?;
            for (i, e) in chunk.iter().enumerate() {
                ins.execute(params![(n * batch + i) as i64, &*e.id, f64::from(e.dur)])?;
            }
            drop(ins);
            tx.commit()?;
        }
        for (n, chunk) in model.base.chunks(batch).enumerate() {
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            let mut ins = tx.prepare_cached("INSERT INTO queue_base_next(pos, track_id) VALUES (?1, ?2)")?;
            for (i, id) in chunk.iter().enumerate() {
                ins.execute(params![(n * batch + i) as i64, &**id])?;
            }
            drop(ins);
            tx.commit()?;
        }
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "DROP TABLE IF EXISTS queue_items_old; DROP TABLE IF EXISTS queue_base_old; \
             ALTER TABLE queue_items RENAME TO queue_items_old; ALTER TABLE queue_items_next RENAME TO queue_items; \
             ALTER TABLE queue_base RENAME TO queue_base_old; ALTER TABLE queue_base_next RENAME TO queue_base;",
        )?;
        let mut meta = tx.prepare_cached("INSERT INTO queue_meta(key, val) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET val = excluded.val")?;
        meta.execute(params!["slot", i64::try_from(slot).unwrap_or(i64::MAX)])?;
        meta.execute(params!["shuffled", i64::from(model.shuffled)])?;
        drop(meta);
        tx.commit()?;
        conn.execute_batch("DROP TABLE queue_items_old; DROP TABLE queue_base_old;")?;
        Ok(())
    }

    /// The last saved queue and slot, or None when nothing was saved. Undo is not persisted; `rev` starts at 0.
    pub fn load(conn: &Connection) -> Result<Option<(QueueModel, u64)>> {
        let meta = |key: &str| -> Result<Option<i64>> {
            Ok(conn.prepare_cached("SELECT val FROM queue_meta WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()?)
        };
        let Some(slot) = meta("slot")? else { return Ok(None) };
        let shuffled = meta("shuffled")?.unwrap_or(0) != 0;
        let mut stmt = conn.prepare("SELECT track_id, dur FROM queue_items ORDER BY pos")?;
        let queue: Vec<QueueEntry> = stmt
            .query_map([], |r| Ok(QueueEntry { id: r.get::<_, String>(0)?.into(), dur: r.get::<_, f64>(1)? as f32 }))?
            .collect::<rusqlite::Result<_>>()?;
        // Base ids share the queue's Arcs.
        let interned: HashSet<Arc<str>> = queue.iter().map(|e| e.id.clone()).collect();
        let mut stmt = conn.prepare("SELECT track_id FROM queue_base ORDER BY pos")?;
        let base: Vec<Arc<str>> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|id| id.map(|id| interned.get(id.as_str()).cloned().unwrap_or_else(|| id.into())))
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some((QueueModel { queue, base, shuffled, undo: None, rev: 0 }, slot.max(0) as u64)))
    }

    /// The queue the UI saved before the tables existed (`session_queue_v1`, plus `shuffle` from `session_v1`), without
    /// ids `dur_of` does not know (as `load_session` drops them). None when there is no such row or nothing known is left.
    /// The row is left in place so an older build still finds it.
    pub fn migrate_legacy(conn: &Connection, dur_of: impl Fn(&str) -> Option<f32>) -> Result<Option<(QueueModel, u64)>> {
        let kv = |key: &str| -> Result<Option<String>> {
            Ok(conn.query_row("SELECT val FROM kv_state WHERE key = ?1", [key], |r| r.get(0)).optional()?)
        };
        let blob: serde_json::Value = kv("session_v1")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let ids = |v: Option<&serde_json::Value>| -> Vec<String> {
            v.and_then(|q| serde_json::from_value(q.clone()).ok()).unwrap_or_default()
        };
        // The pre-release row, else the released (0.9.x) blob that carries the queue inline.
        let (queue, base) = match kv("session_queue_v1")?.and_then(|raw| serde_json::from_str::<(Vec<String>, Vec<String>)>(&raw).ok()) {
            Some(row) => row,
            None => (ids(blob.get("queue")), ids(blob.get("base_queue"))),
        };
        let old_slot = blob.get("slot").and_then(serde_json::Value::as_u64).unwrap_or(0) as usize;
        // Dropped ids before the slot move it back, so it stays on the same track.
        let kept: Vec<(usize, QueueEntry)> =
            queue.into_iter().enumerate().filter_map(|(i, id)| dur_of(&id).map(|dur| (i, QueueEntry::new(id, dur)))).collect();
        if kept.is_empty() {
            return Ok(None);
        }
        let slot = kept.iter().filter(|(i, _)| *i < old_slot).count().min(kept.len() - 1) as u64;
        let queue: Vec<QueueEntry> = kept.into_iter().map(|(_, e)| e).collect();
        let interned: HashSet<Arc<str>> = queue.iter().map(|e| e.id.clone()).collect();
        let base = base.into_iter().filter(|id| dur_of(id).is_some()).map(|id| interned.get(id.as_str()).cloned().unwrap_or_else(|| id.into())).collect();
        let shuffled = blob.get("shuffle").and_then(serde_json::Value::as_bool).unwrap_or(false);
        Ok(Some((QueueModel { queue, base, shuffled, undo: None, rev: 1 }, slot)))
    }

    /// The query's ids with durations, in its order: what Play freezes into the queue (pass it to `QueueModel::replace`).
    pub fn fill_from_query(conn: &Connection, q: &LibraryQuery) -> Result<Vec<QueueEntry>> {
        let (fw, args) = crate::library_query::from_where(q);
        let sql = format!("SELECT tracks.id, COALESCE(tracks.duration, 0.0){fw}{}", crate::library_query::order_by(q));
        let mut stmt = conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params_from_iter(args), |r| {
            Ok(QueueEntry { id: r.get::<_, String>(0)?.into(), dur: r.get::<_, f64>(1)? as f32 })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::{QueueEntry, QueueModel, QueueStore};
    use crate::OrbisStore;
    use orbis_types::Track;
    use orbis_types::catalog_keys::build_shuffled_queue;
    use orbis_types::library_query::{LibraryQuery, QuerySort};
    use std::collections::HashSet;

    // Copies of today's UI helpers (orbis-ui/src/queue/logic.rs before the move) — the reference the model must match.
    fn reorder_slot(queue: &mut Vec<String>, current_slot: &mut usize, from: usize, to: usize) -> bool {
        if from == to || from >= queue.len() || to >= queue.len() {
            return false;
        }
        let item = queue.remove(from);
        queue.insert(to, item);
        if *current_slot == from {
            *current_slot = to;
        } else if from < *current_slot && to >= *current_slot {
            *current_slot -= 1;
        } else if from > *current_slot && to <= *current_slot {
            *current_slot += 1;
        }
        true
    }

    fn remove_slot(queue: &mut Vec<String>, current_slot: &mut usize, idx: usize) -> bool {
        if idx >= queue.len() {
            return false;
        }
        queue.remove(idx);
        if queue.is_empty() {
            *current_slot = 0;
        } else if idx < *current_slot {
            *current_slot -= 1;
        } else if *current_slot >= queue.len() {
            *current_slot = queue.len() - 1;
        }
        true
    }

    fn dedupe_upcoming(queue: &mut Vec<String>, slot: usize) -> usize {
        if slot >= queue.len() {
            return 0;
        }
        let mut seen: HashSet<String> = HashSet::with_capacity(queue.len() - slot);
        seen.insert(queue[slot].clone());
        let mut write = slot + 1;
        let mut removed = 0_usize;
        for read in (slot + 1)..queue.len() {
            if seen.insert(queue[read].clone()) {
                if write != read {
                    queue.swap(write, read);
                }
                write += 1;
            } else {
                removed += 1;
            }
        }
        queue.truncate(write);
        removed
    }

    fn retain_queued(base: &mut Vec<String>, queue: &[String]) {
        let live: HashSet<&str> = queue.iter().map(String::as_str).collect();
        base.retain(|id| live.contains(id.as_str()));
    }

    /// `session.queue` / `session.base_queue` driven by today's `queue/ops.rs` and `play_track_next` code paths.
    #[derive(Debug, Default)]
    struct Model {
        q: Vec<String>,
        base: Vec<String>,
    }

    impl Model {
        fn sync(&mut self, shuffled: bool) {
            if shuffled { retain_queued(&mut self.base, &self.q) } else { self.base = self.q.clone() }
        }
        fn move_row(&mut self, from: usize, to: usize, shuffled: bool) {
            let mut slot = 0;
            if reorder_slot(&mut self.q, &mut slot, from, to) { self.sync(shuffled) }
        }
        fn copy_or_move_next(&mut self, idx: usize, slot: usize, shuffled: bool) {
            if idx >= self.q.len() || idx == slot { return; }
            let target = (slot + 1).min(self.q.len());
            if idx < slot {
                let id = self.q[idx].clone();
                self.q.insert(target, id);
            } else {
                let last = self.q.len() - 1;
                let mut s = slot;
                reorder_slot(&mut self.q, &mut s, idx, target.min(last));
            }
            self.sync(shuffled);
        }
        fn remove_rows(&mut self, positions: &[usize], shuffled: bool) {
            let mut sorted = positions.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            let mut slot = 0;
            let mut any = false;
            for &p in sorted.iter().rev() { any |= remove_slot(&mut self.q, &mut slot, p); }
            if any { self.sync(shuffled) }
        }
        fn truncate_after(&mut self, slot: usize, shuffled: bool) {
            if self.q.len() <= slot + 1 { return; }
            self.q.truncate(slot + 1);
            self.sync(shuffled);
        }
        fn drop_before(&mut self, slot: usize, shuffled: bool) {
            if slot == 0 || self.q.is_empty() { return; }
            self.q.drain(0..slot);
            self.sync(shuffled);
        }
        fn dedupe_from(&mut self, slot: usize, shuffled: bool) -> bool {
            if dedupe_upcoming(&mut self.q, slot) == 0 { return false; }
            self.sync(shuffled);
            true
        }
        fn append(&mut self, ids: &[String]) {
            self.q.extend(ids.iter().cloned());
            self.base.extend(ids.iter().cloned());
        }
        fn insert_next(&mut self, id: &str, slot: usize) {
            let target = (slot + 1).min(self.q.len());
            self.q.insert(target, id.to_string());
            if let Some(cur) = self.q.get(slot)
                && let Some(bp) = self.base.iter().position(|x| x == cur)
            {
                self.base.insert(bp + 1, id.to_string());
            } else {
                self.base.push(id.to_string());
            }
        }
    }

    fn dur_of(id: &str) -> f32 { id.len() as f32 }
    fn entries(ids: &[String]) -> Vec<QueueEntry> { ids.iter().map(|id| QueueEntry::new(id.as_str(), dur_of(id))).collect() }
    fn entry(id: &str) -> QueueEntry { QueueEntry::new(id, dur_of(id)) }
    fn ids(names: &[&str]) -> Vec<String> { names.iter().map(|s| s.to_string()).collect() }
    fn queue_of(m: &QueueModel) -> Vec<String> { m.queue.iter().map(|e| e.id.to_string()).collect() }
    fn base_of(m: &QueueModel) -> Vec<String> { m.base.iter().map(|id| id.to_string()).collect() }

    fn assert_same(qm: &QueueModel, m: &Model, step: &str) {
        assert_eq!(queue_of(qm), m.q, "queue after {step}");
        assert_eq!(base_of(qm), m.base, "base after {step}");
        assert!(qm.queue.iter().all(|e| e.dur == dur_of(&e.id)), "durations travel with ids after {step}");
    }

    fn track(id: &str, title: &str, duration: f64) -> Track {
        Track {
            id: id.into(), title: title.into(), album: "A".into(), artist: "X".into(), genre: "Jazz".into(), duration,
            sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: Vec::new(),
            cover_path: None, audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn store(tag: &str, tracks: &[Track]) -> (OrbisStore, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-qs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
        if !tracks.is_empty() {
            s.save_user_tracks(tracks).unwrap();
            s.sync_display(tracks).unwrap();
        }
        (s, dir)
    }

    #[test]
    fn replace_and_shuffle_match_vec_model() {
        let mut qm = QueueModel::default();
        let base: Vec<String> = (0..40).map(|i| format!("t{}", i % 30)).collect();
        assert!(qm.replace(entries(&base), Some((7, 0xDEAD_BEEF))));
        assert!(qm.shuffled());
        assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 7, 0xDEAD_BEEF));
        assert_eq!(base_of(&qm), base);
        qm.reshuffle(Some("t12"), 42);
        assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 12, 42));
        qm.reshuffle(Some("absent"), 43);
        assert_eq!(queue_of(&qm), build_shuffled_queue(&base, 0, 43));
        assert!(qm.queue.iter().all(|e| e.dur == dur_of(&e.id)));
        qm.unshuffle();
        assert!(!qm.shuffled());
        assert_eq!(queue_of(&qm), base);
        assert!(qm.queue.iter().all(|e| e.dur == dur_of(&e.id)));
        assert!(qm.replace(entries(&base), None));
        assert!(!qm.shuffled());
        assert_eq!(queue_of(&qm), base);
        assert_eq!(qm.len(), 40);
        assert_eq!(qm.id_at(3), Some("t3"));
        assert_eq!(qm.id_at(40), None);
        assert_eq!(qm.position_of("t5"), Some(5), "first match");
        assert_eq!(qm.base_position_of("t5"), Some(5));
        assert_eq!(qm.position_of("nope"), None);
    }

    #[test]
    fn empty_replace_is_a_no_op() {
        let mut qm = QueueModel::default();
        qm.replace(entries(&ids(&["a", "b"])), None);
        let rev = qm.rev();
        assert!(!qm.replace(Vec::new(), Some((0, 1))));
        assert_eq!(qm.rev(), rev);
        assert!(!qm.shuffled());
        assert_eq!(queue_of(&qm), ids(&["a", "b"]));
    }

    #[test]
    fn edits_match_vec_model_shuffled_and_not() {
        for shuffled in [false, true] {
            let mut qm = QueueModel::default();
            let start: Vec<String> = ids(&["a", "b", "c", "d", "e", "b", "f", "g", "c", "h", "i", "j"]);
            let mut m = Model { base: start.clone(), q: if shuffled { build_shuffled_queue(&start, 2, 99) } else { start.clone() } };
            qm.replace(entries(&start), shuffled.then_some((2, 99)));
            assert_same(&qm, &m, "replace");

            let rev = qm.rev();
            qm.move_row(5, 5); m.move_row(5, 5, shuffled); assert_same(&qm, &m, "move same");
            qm.copy_or_move_next(4, 4); m.copy_or_move_next(4, 4, shuffled); assert_same(&qm, &m, "current is a no-op");
            qm.remove_rows(&[99]); assert_same(&qm, &m, "remove out of range");
            assert_eq!(qm.rev(), rev, "no-ops do not bump rev");

            qm.move_row(3, 8); m.move_row(3, 8, shuffled); assert_same(&qm, &m, "move down");
            qm.move_row(9, 4); m.move_row(9, 4, shuffled); assert_same(&qm, &m, "move up");
            qm.copy_or_move_next(1, 4); m.copy_or_move_next(1, 4, shuffled); assert_same(&qm, &m, "copy history next");
            qm.copy_or_move_next(9, 4); m.copy_or_move_next(9, 4, shuffled); assert_same(&qm, &m, "move upcoming next");
            qm.copy_or_move_next(5, 4); m.copy_or_move_next(5, 4, shuffled); assert_same(&qm, &m, "already next");
            qm.insert_next(entry("x"), 3); m.insert_next("x", 3); assert_same(&qm, &m, "insert_next");
            let more = ids(&["y", "a", "z", "y", "j"]);
            qm.append(entries(&more)); m.append(&more); assert_same(&qm, &m, "append");
            qm.remove_rows(&[2]); m.remove_rows(&[2], shuffled); assert_same(&qm, &m, "remove one");
            qm.remove_rows(&[0, 6, 7, 99]); m.remove_rows(&[0, 6, 7, 99], shuffled); assert_same(&qm, &m, "remove many");
            assert!(qm.dedupe_from(1)); assert!(m.dedupe_from(1, shuffled)); assert_same(&qm, &m, "dedupe");
            assert!(!qm.dedupe_from(1)); assert!(!m.dedupe_from(1, shuffled)); assert_same(&qm, &m, "dedupe again");
            qm.drop_before(2); m.drop_before(2, shuffled); assert_same(&qm, &m, "drop_before");
            qm.truncate_after(5); m.truncate_after(5, shuffled); assert_same(&qm, &m, "truncate_after");
            qm.truncate_after(9); m.truncate_after(9, shuffled); assert_same(&qm, &m, "truncate past end");
            qm.insert_next(entry("w"), 9); m.insert_next("w", 9); assert_same(&qm, &m, "insert_next past end");
            assert!(qm.rev() > rev, "edits bump rev");
            qm.clear(); m = Model::default(); assert_same(&qm, &m, "clear");
            qm.insert_next(entry("v"), 0); m.insert_next("v", 0); assert_same(&qm, &m, "insert_next into empty");
        }
    }

    #[test]
    fn undo_restores_one_level() {
        let mut qm = QueueModel::default();
        assert_eq!(qm.undo(), None);
        let start = ids(&["a", "b", "c", "b"]);
        qm.replace(entries(&start), None);
        qm.save_undo(1);
        qm.clear();
        assert_eq!(qm.undo(), Some(1));
        assert_eq!(queue_of(&qm), start);
        assert_eq!(base_of(&qm), start);
        assert_eq!(qm.undo(), None, "a single level");

        // A dedupe saves undo only when it removed something (today's `dedupe_queue_upcoming`).
        qm.save_undo(2);
        qm.truncate_after(2);
        assert!(!qm.dedupe_from(0));
        assert_eq!(qm.undo(), Some(2), "a no-op dedupe keeps the earlier undo");
        assert!(qm.dedupe_from(0));
        assert_eq!(queue_of(&qm), ids(&["a", "b", "c"]));
        assert_eq!(qm.undo(), Some(0));
        assert_eq!(queue_of(&qm), start);
    }

    #[test]
    fn remove_ids_reports_positions() {
        let mut qm = QueueModel::default();
        qm.replace(entries(&ids(&["a", "b", "c", "d"])), Some((1, 5)));
        let q = queue_of(&qm);
        qm.append(entries(&ids(&["a", "e"])));
        let gone: HashSet<String> = ids(&["a", "d"]).into_iter().collect();
        let want: Vec<u64> = q.iter().chain(&ids(&["a", "e"])).enumerate().filter(|(_, id)| gone.contains(*id)).map(|(i, _)| i as u64).collect();
        assert_eq!(qm.remove_ids(&gone), want);
        let left: Vec<String> = q.iter().filter(|id| !gone.contains(*id)).cloned().chain(["e".to_string()]).collect();
        assert_eq!(queue_of(&qm), left);
        assert_eq!(base_of(&qm), ids(&["b", "c", "e"]));
        let rev = qm.rev();
        assert!(qm.remove_ids(&gone).is_empty());
        assert_eq!(qm.rev(), rev);
    }

    #[test]
    fn window_is_capped_at_500() {
        let mut qm = QueueModel::default();
        let all: Vec<String> = (0..600).map(|i| format!("t{i}")).collect();
        qm.append(entries(&all));
        let w = |s, l| qm.window(s, l).iter().map(|e| e.id.to_string()).collect::<Vec<_>>();
        assert_eq!(w(0, 1000), all[..500]);
        assert_eq!(w(550, 100), all[550..]);
        assert!(w(600, 10).is_empty());
        assert!(w(700, 10).is_empty());
    }

    #[test]
    fn remaining_secs_sums_after_slot() {
        let mut qm = QueueModel::default();
        qm.replace(vec![QueueEntry::new("a", 10.0), QueueEntry::new("b", 20.0), QueueEntry::new("c", 30.0), QueueEntry::new("a", 10.0)], None);
        assert_eq!(qm.remaining_secs(0), 60.0);
        assert_eq!(qm.remaining_secs(1), 40.0);
        assert_eq!(qm.remaining_secs(3), 0.0);
        assert_eq!(qm.remaining_secs(9), 0.0);
    }

    fn sample_model() -> QueueModel {
        let mut qm = QueueModel::default();
        let start: Vec<String> = (0..11).map(|i| format!("t{}", i % 7)).collect();
        qm.replace(entries(&start), Some((3, 17)));
        qm.remove_rows(&[4]);
        qm
    }

    fn assert_loaded(s: &OrbisStore, want: &QueueModel, slot: u64) {
        let (got, got_slot) = QueueStore::load(&s.conn).unwrap().expect("saved");
        assert_eq!(got_slot, slot);
        assert_eq!(got.shuffled(), want.shuffled());
        assert_eq!(queue_of(&got), queue_of(want));
        assert_eq!(base_of(&got), base_of(want));
        let durs = |m: &QueueModel| m.queue.iter().map(|e| e.dur).collect::<Vec<_>>();
        assert_eq!(durs(&got), durs(want));
    }

    #[test]
    fn save_then_load_roundtrips() {
        let (s, dir) = store("roundtrip", &[]);
        assert!(QueueStore::load(&s.conn).unwrap().is_none(), "nothing saved yet");
        let mut qm = sample_model();
        QueueStore::save(&s.conn, &qm, 4).unwrap();
        assert_loaded(&s, &qm, 4);
        qm.unshuffle();
        qm.truncate_after(2);
        QueueStore::save(&s.conn, &qm, 1).unwrap();
        assert_loaded(&s, &qm, 1);
        qm.clear();
        QueueStore::save(&s.conn, &qm, 0).unwrap();
        assert_loaded(&s, &qm, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_in_batches_matches_one_pass() {
        let (s, dir) = store("batched", &[]);
        let qm = sample_model();
        QueueStore::save_batched(&s.conn, &qm, 2, 2).unwrap();
        assert_loaded(&s, &qm, 2);
        let tables: i64 = s.conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name LIKE 'queue_%_next' OR name LIKE 'queue_%_old'", [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 0, "no shadow tables left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fill_from_query_freezes_order() {
        let tracks: Vec<Track> = ["Delta", "Alpha", "Echo", "Charlie", "Bravo"].iter().enumerate().map(|(i, t)| track(&format!("t{i}"), t, 10.0 + i as f64)).collect();
        let (s, dir) = store("from-query", &tracks);
        let q = LibraryQuery { sort: QuerySort::Title, ..Default::default() };
        let filled = QueueStore::fill_from_query(&s.conn, &q).unwrap();
        let order = ids(&["t1", "t4", "t3", "t0", "t2"]);
        assert_eq!(filled.iter().map(|e| e.id.to_string()).collect::<Vec<_>>(), order);
        assert_eq!(filled.iter().map(|e| e.dur).collect::<Vec<_>>(), [11.0, 14.0, 13.0, 10.0, 12.0]);
        let mut qm = QueueModel::default();
        qm.replace(filled, None);
        QueueStore::save(&s.conn, &qm, 2).unwrap();

        let mut changed = tracks.clone();
        changed[2].title = "Aardvark".into();
        changed.push(track("t5", "Zulu", 1.0));
        s.save_user_tracks(&changed).unwrap();
        s.sync_display(&changed).unwrap();
        assert_ne!(s.query_ids(&q, 0, u64::MAX).unwrap(), order, "the library order moved");
        assert_loaded(&s, &qm, 2);
        assert_eq!(queue_of(&qm), order, "the queue did not");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn released_inline_queue_migrates_with_its_slot() {
        // 0.9.11 keeps queue, base_queue and slot inside the session_v1 blob (no session_queue_v1 row).
        let dir = std::env::temp_dir().join(format!("orbis-queue-inline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        conn.execute(
            r#"INSERT INTO kv_state (key, val) VALUES ('session_v1', '{"queue":["c","a","gone","b"],"base_queue":["a","b","c"],"slot":3,"shuffle":true}')"#,
            [],
        ).unwrap();
        let (model, slot) = QueueStore::migrate_legacy(&conn, |id| (id != "gone").then_some(60.0)).unwrap().expect("migrated");
        let ids: Vec<String> = model.window(0, 10).iter().map(|e| e.id.to_string()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        assert_eq!(slot, 2, "the slot follows its track past the dropped id");
        assert!(model.shuffled());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
