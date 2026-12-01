//! The play queue and its unshuffled base order in SQLite, so a queue can hold a million ids.
//! Edits follow the UI's Vec rules (`orbis-ui/src/queue`); both orders keep dense positions `0..len`.

use anyhow::Result;
use orbis_types::catalog_keys::build_shuffled_queue;
use orbis_types::library_query::LibraryQuery;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::collections::HashSet;

const QUEUE: &str = "queue_items";
const BASE: &str = "queue_base";
const WINDOW_CAP: u64 = 500;

/// The queue on any read-write connection. Every write is one IMMEDIATE transaction that bumps `rev` once.
/// `shuffled` picks today's base-sync rule after an edit: shuffle on drops base ids gone from the queue, off copies the queue.
pub struct QueueStore<'a> {
    conn: &'a Connection,
}

impl<'a> QueueStore<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    #[allow(clippy::len_without_is_empty)] // callers compare positions against it; emptiness is `len()? == 0`
    pub fn len(&self) -> Result<u64> {
        len(self.conn, QUEUE)
    }

    pub fn rev(&self) -> Result<u64> {
        Ok(meta(self.conn, "rev")?.unwrap_or(0))
    }

    pub fn id_at(&self, pos: u64) -> Result<Option<String>> {
        id_at(self.conn, QUEUE, pos)
    }

    pub fn window(&self, start: u64, limit: u64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare_cached("SELECT track_id FROM queue_items WHERE pos >= ?1 ORDER BY pos LIMIT ?2")?;
        let rows = stmt.query_map(params![i64_of(start), i64_of(limit.min(WINDOW_CAP))], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn base_position_of(&self, id: &str) -> Result<Option<u64>> {
        position_of(self.conn, BASE, id)
    }

    pub fn position_of(&self, id: &str) -> Result<Option<u64>> {
        position_of(self.conn, QUEUE, id)
    }

    /// `base = ids`; the queue is `ids`, or `build_shuffled_queue(ids, anchor, seed)`.
    pub fn replace(&self, ids: &[String], shuffle: Option<(u64, u64)>) -> Result<()> {
        self.write(|tx| set_orders(tx, ids, shuffle))
    }

    /// Freezes the query's current order into `base` (later library changes do not reach the queue) and returns the slot to
    /// play: `start_id`'s position, or 0 when shuffled (then `start_id`, else `seed % len`, leads the queue).
    pub fn replace_from_query(&self, q: &LibraryQuery, start_id: Option<&str>, shuffle_seed: Option<u64>) -> Result<u64> {
        self.write(|tx| {
            let ids = crate::library_query::ids(tx, q, 0, u64::MAX)?;
            let start = start_id.and_then(|s| ids.iter().position(|id| id == s)).map(|p| p as u64);
            let shuffle = shuffle_seed.map(|seed| (start.unwrap_or(seed % (ids.len() as u64).max(1)), seed));
            set_orders(tx, &ids, shuffle)?;
            Ok(if shuffle.is_some() { 0 } else { start.unwrap_or(0) })
        })
    }

    /// Shuffle on: `anchor_id`'s first base position (0 if absent) leads, the rest is shuffled.
    pub fn reshuffle(&self, anchor_id: Option<&str>, seed: u64) -> Result<()> {
        self.write(|tx| {
            let base = all(tx, BASE)?;
            let anchor = anchor_id.and_then(|a| base.iter().position(|id| id == a)).unwrap_or(0);
            fill(tx, QUEUE, &build_shuffled_queue(&base, anchor, seed))
        })
    }

    pub fn unshuffle(&self) -> Result<()> {
        self.write(|tx| copy(tx, BASE, QUEUE))
    }

    pub fn append(&self, ids: &[String]) -> Result<()> {
        self.write(|tx| {
            push(tx, QUEUE, ids)?;
            push(tx, BASE, ids)
        })
    }

    /// `play_track_next`: queue position `slot + 1`; in base right after `current_id`'s first position, else at the end.
    pub fn insert_next(&self, id: &str, slot: u64, current_id: Option<&str>) -> Result<()> {
        self.write(|tx| {
            insert_at(tx, QUEUE, (slot + 1).min(len(tx, QUEUE)?), id)?;
            let after_cur = match current_id {
                Some(cur) => position_of(tx, BASE, cur)?.map(|p| p + 1),
                None => None,
            };
            let at = match after_cur {
                Some(p) => p,
                None => len(tx, BASE)?,
            };
            insert_at(tx, BASE, at, id)
        })
    }

    /// The caller guarantees both positions are after the current slot, so the slot does not move.
    pub fn move_row(&self, from: u64, to: u64, shuffled: bool) -> Result<()> {
        self.write(|tx| {
            let n = len(tx, QUEUE)?;
            if from == to || from >= n || to >= n {
                return Ok(());
            }
            move_in(tx, QUEUE, from, to)?;
            sync_base(tx, shuffled)
        })
    }

    /// `play_slot_next`: a history row is copied to `slot + 1`, a later row is moved there. The slot does not move.
    pub fn copy_or_move_next(&self, idx: u64, slot: u64, shuffled: bool) -> Result<()> {
        self.write(|tx| {
            let n = len(tx, QUEUE)?;
            if idx >= n || idx == slot {
                return Ok(());
            }
            let target = (slot + 1).min(n);
            if idx < slot {
                let id = id_at(tx, QUEUE, idx)?.unwrap_or_default();
                insert_at(tx, QUEUE, target, &id)?;
            } else if idx != target.min(n - 1) {
                move_in(tx, QUEUE, idx, target.min(n - 1))?;
            }
            sync_base(tx, shuffled)
        })
    }

    /// Positions refer to the queue before the call; out-of-range ones are ignored. The caller fixes the slot.
    pub fn remove_rows(&self, positions: &[u64], shuffled: bool) -> Result<()> {
        self.write(|tx| {
            let n = len(tx, QUEUE)?;
            let mut del = tx.prepare_cached("DELETE FROM queue_items WHERE pos = ?1")?;
            let mut lo = None;
            for &p in positions.iter().filter(|&&p| p < n) {
                del.execute([i64_of(p)])?;
                lo = Some(lo.map_or(p, |l: u64| l.min(p)));
            }
            let Some(lo) = lo else { return Ok(()) };
            renumber(tx, QUEUE, lo)?;
            sync_base(tx, shuffled)
        })
    }

    pub fn truncate_after(&self, slot: u64, shuffled: bool) -> Result<()> {
        self.write(|tx| {
            if len(tx, QUEUE)? <= slot + 1 {
                return Ok(());
            }
            tx.execute("DELETE FROM queue_items WHERE pos > ?1", [i64_of(slot)])?;
            sync_base(tx, shuffled)
        })
    }

    /// Drops the history before `slot`; the caller then sets the slot to 0.
    pub fn drop_before(&self, slot: u64, shuffled: bool) -> Result<()> {
        self.write(|tx| {
            if slot == 0 || len(tx, QUEUE)? == 0 {
                return Ok(());
            }
            tx.execute("DELETE FROM queue_items WHERE pos < ?1", [i64_of(slot)])?;
            renumber(tx, QUEUE, 0)?;
            sync_base(tx, shuffled)
        })
    }

    /// Keeps the first copy of each id within `slot..`. Like today it saves the undo itself, and only when it removes
    /// something, so a no-op dedupe keeps the earlier undo.
    pub fn dedupe_from(&self, slot: u64, shuffled: bool) -> Result<bool> {
        const DUPES: &str = "SELECT pos FROM (SELECT pos, ROW_NUMBER() OVER (PARTITION BY track_id ORDER BY pos) AS rn \
                             FROM queue_items WHERE pos >= ?1) WHERE rn > 1";
        self.write(|tx| {
            let first: Option<i64> = tx.query_row(&format!("SELECT MIN(pos) FROM ({DUPES})"), [i64_of(slot)], |r| r.get(0))?;
            let Some(first) = first else { return Ok(false) };
            save_undo(tx, slot)?;
            tx.execute(&format!("DELETE FROM queue_items WHERE pos IN ({DUPES})"), [i64_of(slot)])?;
            renumber(tx, QUEUE, first as u64)?;
            sync_base(tx, shuffled)?;
            Ok(true)
        })
    }

    pub fn clear(&self) -> Result<()> {
        self.write(|tx| Ok(tx.execute_batch("DELETE FROM queue_items; DELETE FROM queue_base;")?))
    }

    /// Library removal: drops the ids from both orders and returns the removed queue positions (ascending, as they were
    /// before the call) so the caller can fix the slot.
    pub fn remove_ids(&self, ids: &HashSet<String>) -> Result<Vec<u64>> {
        self.write(|tx| {
            tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS queue_gone(id TEXT PRIMARY KEY); DELETE FROM temp.queue_gone;")?;
            let mut ins = tx.prepare_cached("INSERT OR IGNORE INTO temp.queue_gone(id) VALUES (?1)")?;
            for id in ids {
                ins.execute([id])?;
            }
            let mut removed = delete_where(tx, QUEUE, "track_id IN (SELECT id FROM temp.queue_gone)")?;
            delete_where(tx, BASE, "track_id IN (SELECT id FROM temp.queue_gone)")?;
            tx.execute("DELETE FROM temp.queue_gone", [])?;
            removed.sort_unstable();
            Ok(removed)
        })
    }

    /// One undo level: copies both orders and the slot.
    pub fn save_undo(&self, slot: u64) -> Result<()> {
        self.write(|tx| save_undo(tx, slot))
    }

    /// Restores the saved orders, forgets them, and returns the saved slot (clamped like today), or None when none was saved.
    pub fn undo(&self) -> Result<Option<u64>> {
        self.write(|tx| {
            let Some(slot) = meta(tx, "undo_slot")? else { return Ok(None) };
            copy(tx, "queue_undo_items", QUEUE)?;
            copy(tx, "queue_undo_base", BASE)?;
            tx.execute_batch("DELETE FROM queue_undo_items; DELETE FROM queue_undo_base; DELETE FROM queue_meta WHERE key = 'undo_slot';")?;
            Ok(Some(slot.min(len(tx, QUEUE)?.saturating_sub(1))))
        })
    }

    /// Seconds of the rows after `slot`; ids with no catalog row count as 0.
    pub fn remaining_secs(&self, slot: u64) -> Result<f64> {
        Ok(self.conn.prepare_cached(
            "SELECT COALESCE(SUM(t.duration), 0.0) FROM queue_items q JOIN tracks t ON t.id = q.track_id WHERE q.pos > ?1",
        )?
        .query_row([i64_of(slot)], |r| r.get(0))?)
    }

    fn write<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let tx = Transaction::new_unchecked(self.conn, TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.execute("INSERT INTO queue_meta(key, val) VALUES ('rev', 1) ON CONFLICT(key) DO UPDATE SET val = val + 1", [])?;
        tx.commit()?;
        Ok(out)
    }
}

fn i64_of(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn meta(conn: &Connection, key: &str) -> Result<Option<u64>> {
    let v: Option<i64> = conn.prepare_cached("SELECT val FROM queue_meta WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()?;
    Ok(v.map(|v| v as u64))
}

/// Positions are dense, so the length is the last position + 1 (a rowid lookup, not a scan).
fn len(conn: &Connection, table: &str) -> Result<u64> {
    let n: i64 = conn.prepare_cached(&format!("SELECT COALESCE(MAX(pos) + 1, 0) FROM {table}"))?.query_row([], |r| r.get(0))?;
    Ok(n as u64)
}

fn id_at(conn: &Connection, table: &str, pos: u64) -> Result<Option<String>> {
    Ok(conn.prepare_cached(&format!("SELECT track_id FROM {table} WHERE pos = ?1"))?.query_row([i64_of(pos)], |r| r.get(0)).optional()?)
}

fn position_of(conn: &Connection, table: &str, id: &str) -> Result<Option<u64>> {
    let p: Option<i64> = conn.prepare_cached(&format!("SELECT MIN(pos) FROM {table} WHERE track_id = ?1"))?.query_row([id], |r| r.get(0))?;
    Ok(p.map(|p| p as u64))
}

fn all(conn: &Connection, table: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(&format!("SELECT track_id FROM {table} ORDER BY pos"))?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn set_orders(tx: &Connection, ids: &[String], shuffle: Option<(u64, u64)>) -> Result<()> {
    fill(tx, BASE, ids)?;
    match shuffle {
        Some((anchor, seed)) => fill(tx, QUEUE, &build_shuffled_queue(ids, usize::try_from(anchor).unwrap_or(usize::MAX), seed)),
        None => fill(tx, QUEUE, ids),
    }
}

fn fill(tx: &Connection, table: &str, ids: &[String]) -> Result<()> {
    tx.execute(&format!("DELETE FROM {table}"), [])?;
    push(tx, table, ids)
}

fn push(tx: &Connection, table: &str, ids: &[String]) -> Result<()> {
    let start = len(tx, table)?;
    let mut ins = tx.prepare_cached(&format!("INSERT INTO {table}(pos, track_id) VALUES (?1, ?2)"))?;
    for (i, id) in ids.iter().enumerate() {
        ins.execute(params![i64_of(start + i as u64), id])?;
    }
    Ok(())
}

fn copy(tx: &Connection, from: &str, to: &str) -> Result<()> {
    tx.execute(&format!("DELETE FROM {to}"), [])?;
    tx.execute(&format!("INSERT INTO {to}(pos, track_id) SELECT pos, track_id FROM {from}"), [])?;
    Ok(())
}

fn save_undo(tx: &Connection, slot: u64) -> Result<()> {
    copy(tx, QUEUE, "queue_undo_items")?;
    copy(tx, BASE, "queue_undo_base")?;
    tx.execute("INSERT INTO queue_meta(key, val) VALUES ('undo_slot', ?1) ON CONFLICT(key) DO UPDATE SET val = excluded.val", [i64_of(slot)])?;
    Ok(())
}

fn sync_base(tx: &Connection, shuffled: bool) -> Result<()> {
    if shuffled {
        delete_where(tx, BASE, "track_id NOT IN (SELECT track_id FROM queue_items)")?;
        Ok(())
    } else {
        copy(tx, QUEUE, BASE)
    }
}

/// Deletes the matching rows, closes the gaps, and returns the deleted positions.
fn delete_where(tx: &Connection, table: &str, cond: &str) -> Result<Vec<u64>> {
    let mut stmt = tx.prepare(&format!("DELETE FROM {table} WHERE {cond} RETURNING pos"))?;
    let gone: Vec<u64> = stmt.query_map([], |r| r.get::<_, i64>(0))?.map(|p| p.map(|p| p as u64)).collect::<rusqlite::Result<_>>()?;
    if let Some(&lo) = gone.iter().min() {
        renumber(tx, table, lo)?;
    }
    Ok(gone)
}

fn insert_at(tx: &Connection, table: &str, pos: u64, id: &str) -> Result<()> {
    shift(tx, table, pos, u64::MAX, 1)?;
    tx.prepare_cached(&format!("INSERT INTO {table}(pos, track_id) VALUES (?1, ?2)"))?.execute(params![i64_of(pos), id])?;
    Ok(())
}

fn move_in(tx: &Connection, table: &str, from: u64, to: u64) -> Result<()> {
    let id = id_at(tx, table, from)?.unwrap_or_default();
    tx.prepare_cached(&format!("DELETE FROM {table} WHERE pos = ?1"))?.execute([i64_of(from)])?;
    if from < to { shift(tx, table, from + 1, to + 1, -1)? } else { shift(tx, table, to, from, 1)? }
    tx.prepare_cached(&format!("INSERT INTO {table}(pos, track_id) VALUES (?1, ?2)"))?.execute(params![i64_of(to), id])?;
    Ok(())
}

/// Adds `delta` to the positions in `lo..hi`. Two phases (park at `-1 - new`, then flip back) so no step hits a taken key.
fn shift(tx: &Connection, table: &str, lo: u64, hi: u64, delta: i64) -> Result<()> {
    tx.prepare_cached(&format!("UPDATE {table} SET pos = -1 - (pos + ?3) WHERE pos >= ?1 AND pos < ?2"))?
        .execute(params![i64_of(lo), i64_of(hi), delta])?;
    tx.prepare_cached(&format!("UPDATE {table} SET pos = -1 - pos WHERE pos < 0"))?.execute([])?;
    Ok(())
}

/// Makes the positions from `lo` on dense again after deletes, with the same two phases as `shift`.
fn renumber(tx: &Connection, table: &str, lo: u64) -> Result<()> {
    tx.prepare_cached(&format!(
        "UPDATE {table} SET pos = -1 - r.rn FROM \
           (SELECT pos AS old, ?1 + ROW_NUMBER() OVER (ORDER BY pos) - 1 AS rn FROM {table} WHERE pos >= ?1) AS r \
         WHERE {table}.pos = r.old"
    ))?
    .execute([i64_of(lo)])?;
    tx.prepare_cached(&format!("UPDATE {table} SET pos = -1 - pos WHERE pos < 0"))?.execute([])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::QueueStore;
    use crate::OrbisStore;
    use orbis_types::Track;
    use orbis_types::catalog_keys::build_shuffled_queue;
    use orbis_types::library_query::{LibraryQuery, QuerySort};
    use std::collections::HashSet;

    // Copies of today's UI helpers (orbis-ui/src/queue/logic.rs) — the model the store must match.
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

    fn ids(names: &[&str]) -> Vec<String> { names.iter().map(|s| s.to_string()).collect() }

    fn table(s: &OrbisStore, t: &str) -> Vec<String> {
        let mut stmt = s.conn.prepare(&format!("SELECT pos, track_id FROM {t} ORDER BY pos")).unwrap();
        let rows: Vec<(i64, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert!(rows.iter().enumerate().all(|(i, (p, _))| *p == i as i64), "{t} positions are dense: {rows:?}");
        rows.into_iter().map(|(_, id)| id).collect()
    }

    fn assert_same(s: &OrbisStore, m: &Model, step: &str) {
        assert_eq!(table(s, "queue_items"), m.q, "queue after {step}");
        assert_eq!(table(s, "queue_base"), m.base, "base after {step}");
    }

    #[test]
    fn replace_and_shuffle_match_vec_model() {
        let (s, dir) = store("shuffle", &[]);
        let qs = QueueStore::new(&s.conn);
        let base: Vec<String> = (0..40).map(|i| format!("t{}", i % 30)).collect();
        qs.replace(&base, Some((7, 0xDEAD_BEEF))).unwrap();
        assert_eq!(table(&s, "queue_items"), build_shuffled_queue(&base, 7, 0xDEAD_BEEF));
        assert_eq!(table(&s, "queue_base"), base);
        qs.reshuffle(Some("t12"), 42).unwrap();
        assert_eq!(table(&s, "queue_items"), build_shuffled_queue(&base, 12, 42));
        qs.reshuffle(Some("absent"), 43).unwrap();
        assert_eq!(table(&s, "queue_items"), build_shuffled_queue(&base, 0, 43));
        qs.unshuffle().unwrap();
        assert_eq!(table(&s, "queue_items"), base);
        qs.replace(&base, None).unwrap();
        assert_eq!(table(&s, "queue_items"), base);
        assert_eq!(qs.len().unwrap(), 40);
        assert_eq!(qs.id_at(3).unwrap().as_deref(), Some("t3"));
        assert_eq!(qs.id_at(40).unwrap(), None);
        assert_eq!(qs.position_of("t5").unwrap(), Some(5), "first match");
        assert_eq!(qs.base_position_of("t5").unwrap(), Some(5));
        assert_eq!(qs.position_of("nope").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_match_vec_model_shuffled_and_not() {
        for shuffled in [false, true] {
            let (s, dir) = store(&format!("edits-{shuffled}"), &[]);
            let qs = QueueStore::new(&s.conn);
            let start: Vec<String> = ids(&["a", "b", "c", "d", "e", "b", "f", "g", "c", "h", "i", "j"]);
            let mut m = Model { base: start.clone(), q: if shuffled { build_shuffled_queue(&start, 2, 99) } else { start.clone() } };
            qs.replace(&start, shuffled.then_some((2, 99))).unwrap();
            assert_same(&s, &m, "replace");
            let rev0 = qs.rev().unwrap();

            qs.move_row(3, 8, shuffled).unwrap(); m.move_row(3, 8, shuffled); assert_same(&s, &m, "move down");
            qs.move_row(9, 4, shuffled).unwrap(); m.move_row(9, 4, shuffled); assert_same(&s, &m, "move up");
            qs.move_row(5, 5, shuffled).unwrap(); m.move_row(5, 5, shuffled); assert_same(&s, &m, "move same");
            qs.copy_or_move_next(1, 4, shuffled).unwrap(); m.copy_or_move_next(1, 4, shuffled); assert_same(&s, &m, "copy history next");
            qs.copy_or_move_next(9, 4, shuffled).unwrap(); m.copy_or_move_next(9, 4, shuffled); assert_same(&s, &m, "move upcoming next");
            qs.copy_or_move_next(5, 4, shuffled).unwrap(); m.copy_or_move_next(5, 4, shuffled); assert_same(&s, &m, "already next");
            qs.copy_or_move_next(4, 4, shuffled).unwrap(); m.copy_or_move_next(4, 4, shuffled); assert_same(&s, &m, "current is a no-op");
            qs.insert_next("x", 3, m.q.get(3).map(String::as_str)).unwrap(); m.insert_next("x", 3); assert_same(&s, &m, "insert_next");
            qs.append(&ids(&["y", "a", "z", "y", "j"])).unwrap(); m.append(&ids(&["y", "a", "z", "y", "j"])); assert_same(&s, &m, "append");
            qs.remove_rows(&[2], shuffled).unwrap(); m.remove_rows(&[2], shuffled); assert_same(&s, &m, "remove one");
            qs.remove_rows(&[0, 6, 7, 99], shuffled).unwrap(); m.remove_rows(&[0, 6, 7, 99], shuffled); assert_same(&s, &m, "remove many");
            assert!(qs.dedupe_from(1, shuffled).unwrap()); assert!(m.dedupe_from(1, shuffled)); assert_same(&s, &m, "dedupe");
            assert!(!qs.dedupe_from(1, shuffled).unwrap()); assert!(!m.dedupe_from(1, shuffled)); assert_same(&s, &m, "dedupe again");
            qs.drop_before(2, shuffled).unwrap(); m.drop_before(2, shuffled); assert_same(&s, &m, "drop_before");
            qs.truncate_after(5, shuffled).unwrap(); m.truncate_after(5, shuffled); assert_same(&s, &m, "truncate_after");
            qs.truncate_after(9, shuffled).unwrap(); m.truncate_after(9, shuffled); assert_same(&s, &m, "truncate past end");
            let cur = m.q.get(9).cloned();
            qs.insert_next("w", 9, cur.as_deref()).unwrap(); m.insert_next("w", 9); assert_same(&s, &m, "insert_next past end");
            qs.clear().unwrap(); m = Model::default(); assert_same(&s, &m, "clear");
            qs.insert_next("v", 0, None).unwrap(); m.insert_next("v", 0); assert_same(&s, &m, "insert_next into empty");
            assert!(qs.rev().unwrap() > rev0, "writes bump rev");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn undo_restores_one_level() {
        let (s, dir) = store("undo", &[]);
        let qs = QueueStore::new(&s.conn);
        assert_eq!(qs.undo().unwrap(), None);
        let start = ids(&["a", "b", "c", "b"]);
        qs.replace(&start, None).unwrap();
        qs.save_undo(1).unwrap();
        qs.clear().unwrap();
        assert_eq!(qs.undo().unwrap(), Some(1));
        assert_eq!(table(&s, "queue_items"), start);
        assert_eq!(table(&s, "queue_base"), start);
        assert_eq!(qs.undo().unwrap(), None, "a single level");

        // A dedupe saves undo only when it removed something (today's `dedupe_queue_upcoming`).
        qs.save_undo(2).unwrap();
        qs.truncate_after(2, false).unwrap();
        assert!(!qs.dedupe_from(0, false).unwrap());
        assert_eq!(qs.undo().unwrap(), Some(2), "a no-op dedupe keeps the earlier undo");
        assert!(qs.dedupe_from(0, false).unwrap());
        assert_eq!(table(&s, "queue_items"), ids(&["a", "b", "c"]));
        assert_eq!(qs.undo().unwrap(), Some(0));
        assert_eq!(table(&s, "queue_items"), start);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_ids_reports_positions() {
        let (s, dir) = store("remove-ids", &[]);
        let qs = QueueStore::new(&s.conn);
        qs.replace(&ids(&["a", "b", "c", "d"]), Some((1, 5))).unwrap();
        let q = table(&s, "queue_items");
        qs.append(&ids(&["a", "e"])).unwrap();
        let gone: HashSet<String> = ids(&["a", "d"]).into_iter().collect();
        let want: Vec<u64> = q.iter().chain(&ids(&["a", "e"])).enumerate().filter(|(_, id)| gone.contains(*id)).map(|(i, _)| i as u64).collect();
        assert_eq!(qs.remove_ids(&gone).unwrap(), want);
        let left: Vec<String> = q.iter().filter(|id| !gone.contains(*id)).cloned().chain(["e".to_string()]).collect();
        assert_eq!(table(&s, "queue_items"), left);
        assert_eq!(table(&s, "queue_base"), ids(&["b", "c", "e"]));
        assert!(qs.remove_ids(&gone).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_is_capped_at_500() {
        let (s, dir) = store("window", &[]);
        let qs = QueueStore::new(&s.conn);
        let all: Vec<String> = (0..600).map(|i| format!("t{i}")).collect();
        qs.append(&all).unwrap();
        assert_eq!(qs.window(0, 1000).unwrap(), all[..500]);
        assert_eq!(qs.window(550, 100).unwrap(), all[550..]);
        assert!(qs.window(600, 10).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remaining_secs_sums_after_slot() {
        let (s, dir) = store("remaining", &[track("a", "A", 10.0), track("b", "B", 20.0), track("c", "C", 30.0)]);
        let qs = QueueStore::new(&s.conn);
        qs.replace(&ids(&["a", "b", "c", "missing", "a"]), None).unwrap();
        assert_eq!(qs.remaining_secs(0).unwrap(), 60.0);
        assert_eq!(qs.remaining_secs(1).unwrap(), 40.0);
        assert_eq!(qs.remaining_secs(4).unwrap(), 0.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_from_query_freezes_order() {
        let tracks: Vec<Track> = ["Delta", "Alpha", "Echo", "Charlie", "Bravo"].iter().enumerate().map(|(i, t)| track(&format!("t{i}"), t, 1.0)).collect();
        let (s, dir) = store("from-query", &tracks);
        let qs = QueueStore::new(&s.conn);
        let q = LibraryQuery { sort: QuerySort::Title, ..Default::default() };
        let order = s.query_ids(&q, 0, u64::MAX).unwrap();
        assert_eq!(order, ids(&["t1", "t4", "t3", "t0", "t2"]));

        assert_eq!(qs.replace_from_query(&q, Some("t3"), None).unwrap(), 2);
        assert_eq!(table(&s, "queue_items"), order);
        assert_eq!(table(&s, "queue_base"), order);

        let mut changed = tracks.clone();
        changed[2].title = "Aardvark".into();
        changed.push(track("t5", "Zulu", 1.0));
        s.save_user_tracks(&changed).unwrap();
        s.sync_display(&changed).unwrap();
        assert_ne!(s.query_ids(&q, 0, u64::MAX).unwrap(), order, "the library order moved");
        assert_eq!(table(&s, "queue_items"), order, "the queue did not");

        assert_eq!(qs.replace_from_query(&q, Some("t3"), Some(77)).unwrap(), 0);
        let now = s.query_ids(&q, 0, u64::MAX).unwrap();
        let p = now.iter().position(|id| id == "t3").unwrap();
        assert_eq!(table(&s, "queue_items"), build_shuffled_queue(&now, p, 77));
        assert_eq!(qs.replace_from_query(&q, None, Some(77)).unwrap(), 0);
        assert_eq!(table(&s, "queue_items"), build_shuffled_queue(&now, (77 % now.len() as u64) as usize, 77));
        assert_eq!(table(&s, "queue_base"), now);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
