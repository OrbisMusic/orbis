use orbis_types::catalog_keys::build_shuffled_queue;
use orbis_types::queue_rules::retain_queued;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// One queued track: its catalog row (`tracks.rowid`, fixed from the first ingest) and duration, 16 bytes (R11).
/// Equality and hashing use the row only (`dedupe_upcoming` keys on it); `dur` follows from the row.
#[derive(Debug, Clone)]
pub struct QueueEntry {
    pub row: i64,
    pub dur: f32,
}

impl QueueEntry {
    pub fn new(row: i64, dur: f32) -> Self {
        Self { row, dur }
    }
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.row == other.row
    }
}

impl Eq for QueueEntry {}

impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.row.hash(state);
    }
}

const WINDOW_CAP: u64 = 500;

type Undo = (Vec<QueueEntry>, Vec<i64>, bool, u64);

#[derive(Debug, Default)]
pub struct QueueModel {
    pub(super) queue: Vec<QueueEntry>,
    pub(super) base: Vec<i64>,
    pub(super) shuffled: bool,
    pub(super) undo: Option<Undo>,
    pub(super) rev: u64,
    /// `(rev, slot, seconds)` of the last [`Self::remaining_secs`]: a snapshot per volume tick must not add a million durations.
    pub(super) remaining: std::sync::Mutex<Option<(u64, u64, f64)>>,
}

impl QueueModel {
    /// What `QueueStore::save` reads (orders, shuffle flag, rev) without the undo copy, to hand to a saver thread.
    pub fn persist_copy(&self) -> Self {
        Self { queue: self.queue.clone(), base: self.base.clone(), shuffled: self.shuffled, undo: None, rev: self.rev, remaining: Default::default() }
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

    pub fn row_at(&self, pos: u64) -> Option<i64> {
        self.queue.get(at(pos)).map(|e| e.row)
    }

    /// At most 500 entries from `start`.
    pub fn window(&self, start: u64, limit: u64) -> &[QueueEntry] {
        let s = at(start).min(self.queue.len());
        let n = at(limit.min(WINDOW_CAP)).min(self.queue.len() - s);
        &self.queue[s..s + n]
    }

    pub fn position_of(&self, row: i64) -> Option<u64> {
        self.queue.iter().position(|e| e.row == row).map(|p| p as u64)
    }

    pub fn base_position_of(&self, row: i64) -> Option<u64> {
        self.base.iter().position(|&r| r == row).map(|p| p as u64)
    }

    /// Seconds of the entries after `slot`.
    pub fn remaining_secs(&self, slot: u64) -> f64 {
        let mut cached = self.remaining.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((rev, s, secs)) = *cached
            && rev == self.rev
            && s == slot
        {
            return secs;
        }
        let secs = self.queue.iter().skip(at(slot).saturating_add(1)).map(|e| f64::from(e.dur)).sum();
        *cached = Some((self.rev, slot, secs));
        secs
    }

    /// `start_queue`: `base = entries`; the queue is `entries`, or `build_shuffled_queue(entries, anchor, seed)` with shuffle
    /// on. No entries is a no-op that returns false, as `start_queue` returns early.
    pub fn replace(&mut self, entries: Vec<QueueEntry>, shuffle: Option<(u64, u64)>) -> bool {
        if entries.is_empty() {
            return false;
        }
        self.undo = None;
        self.base = entries.iter().map(|e| e.row).collect();
        self.queue = match shuffle {
            Some((anchor, seed)) => build_shuffled_queue(&entries, at(anchor), seed),
            None => entries,
        };
        self.shuffled = shuffle.is_some();
        self.bump();
        true
    }

    /// Shuffle on: `anchor`'s first base position (0 if absent) leads, the rest is shuffled.
    pub fn reshuffle(&mut self, anchor: Option<i64>, seed: u64) {
        let anchor = anchor.and_then(|a| self.base.iter().position(|&r| r == a)).unwrap_or(0);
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
        self.base.extend(entries.iter().map(|e| e.row));
        self.queue.extend(entries);
        self.bump();
    }

    /// `play_track_next` on a non-empty queue (an empty one is the caller's `replace`): queue position `slot + 1`; in base
    /// right after the current row's first position, else at the end.
    pub fn insert_next(&mut self, entry: QueueEntry, slot: u64) {
        let target = at(slot).saturating_add(1).min(self.queue.len());
        let row = entry.row;
        self.queue.insert(target, entry);
        match self.queue.get(at(slot)).and_then(|cur| self.base.iter().position(|&x| x == cur.row)) {
            Some(bp) => self.base.insert(bp + 1, row),
            None => self.base.push(row),
        }
        self.bump();
    }

    /// Today's `sync_base_queue` after an edit: shuffle on drops base rows gone from the queue, off copies the queue.
    pub(super) fn sync_base(&mut self) {
        let rows: Vec<i64> = self.queue.iter().map(|e| e.row).collect();
        if self.shuffled {
            retain_queued(&mut self.base, &rows)
        } else {
            self.base = rows
        }
        self.bump();
    }

    fn with_durations(&self, rows: Vec<i64>) -> Vec<QueueEntry> {
        let durs: HashMap<i64, f32> = self.queue.iter().map(|e| (e.row, e.dur)).collect();
        rows.into_iter().map(|row| QueueEntry { row, dur: durs.get(&row).copied().unwrap_or(0.0) }).collect()
    }

    pub(super) fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }
}

pub(super) fn at(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}
