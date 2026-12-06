//! Catalog rows looked up by track id, capped at `MAX_TRACKS`; misses of one frame go out as one `Rows` read.
//! The UI's only rows by id: pages put the rows they read here too, so a row on screen is found at once.

use super::lru::Lru;
use orbis_types::{QueryHandle, Track};
use std::cell::RefCell;
use std::collections::HashSet;

/// Rows kept (million-track spec).
pub const MAX_TRACKS: usize = 1_000;

pub struct TrackCache {
    /// Id -> (generation it was read at, row).
    rows: Lru<String, (u64, Track)>,
    pending: HashSet<String>,
    /// Misses not sent yet; the next flush asks for all of them at once.
    missing: Vec<String>,
    /// Bumped on every catalog change; older rows stay shown until their refresh lands.
    generation: u64,
    /// A row landed since the last `invalidate`.
    fresh: bool,
    /// Ids the library has no row for at this generation: never asked again before the next change.
    absent: HashSet<String>,
    /// Ids a render looked up (`lookup`) that are missing or stale; `ask_looked_up` queues them.
    looked_up: RefCell<Vec<String>>,
    looked_up_seen: RefCell<HashSet<String>>,
    /// The playing track: its row is read at render time (`lookup` does not mark use), so it must outlive page landings.
    pinned: Option<String>,
    pub(super) queries: QueryHandle,
}

impl TrackCache {
    pub fn new(queries: QueryHandle) -> Self {
        Self {
            rows: Lru::new(MAX_TRACKS),
            pending: HashSet::new(),
            missing: Vec::new(),
            generation: 0,
            fresh: false,
            absent: HashSet::new(),
            looked_up: RefCell::default(),
            looked_up_seen: RefCell::default(),
            pinned: None,
            queries,
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// The row read last for `id` (possibly before the last change, until its refresh lands).
    pub fn cached(&self, id: &str) -> Option<&Track> {
        self.rows.get(id).map(|(_, t)| t)
    }

    pub fn is_absent(&self, id: &str) -> bool {
        self.absent.contains(id)
    }

    /// Like [`Self::cached`] from code that sees only `&self` (renders): a missing or stale row is noted for
    /// `ask_looked_up` (event loop); true in `.1` when this is the first note since the last one (the caller wakes the event loop).
    pub fn lookup(&self, id: &str) -> (Option<&Track>, bool) {
        let row = self.rows.get(id);
        if row.is_some_and(|(read_at, _)| *read_at == self.generation) || self.absent.contains(id) || self.pending.contains(id) {
            return (row.map(|(_, t)| t), false);
        }
        let mut seen = self.looked_up_seen.borrow_mut();
        if seen.insert(id.to_owned()) {
            let mut asked = self.looked_up.borrow_mut();
            let first = asked.is_empty();
            asked.push(id.to_owned());
            return (row.map(|(_, t)| t), first);
        }
        (row.map(|(_, t)| t), false)
    }

    /// Queues the ids renders looked up; true when a flush is due.
    #[allow(dead_code)]
    pub(super) fn queue_looked_up(&mut self) -> bool {
        self.looked_up_seen.get_mut().clear();
        let ids = std::mem::take(self.looked_up.get_mut());
        ids.iter().fold(false, |due, id| self.queue(id) | due)
    }

    /// Rows another read brought (a page, an action's read): kept as current.
    pub fn remember(&mut self, rows: &[Track]) {
        for t in rows {
            self.absent.remove(&t.id);
            self.rows.insert(t.id.clone(), (self.generation, t.clone()));
        }
        let pinned = self.pinned.as_deref();
        self.rows.evict(|k| Some(k.as_str()) == pinned);
    }

    /// Keeps `track` (the one playing, from the core's snapshot) in the cache until another one is pinned.
    pub fn pin(&mut self, track: Option<&Track>) {
        self.pinned = track.map(|t| t.id.clone());
        if let Some(t) = track.filter(|t| self.rows.get(&t.id).is_none()) {
            self.rows.insert(t.id.clone(), (self.generation, t.clone()));
        }
    }

    /// Marks `id` used and queues a read when it is missing or older than the last change; true when the queue was empty
    /// (the caller schedules one flush).
    pub(super) fn queue(&mut self, id: &str) -> bool {
        let generation = self.generation;
        let current = self.rows.touch(id).is_some_and(|(read_at, _)| *read_at == generation);
        if current || self.pending.contains(id) || self.absent.contains(id) {
            return false;
        }
        self.pending.insert(id.to_owned());
        self.missing.push(id.to_owned());
        self.missing.len() == 1
    }

    /// The queued ids and the generation to read them at.
    pub(super) fn take_missing(&mut self) -> Option<(u64, Vec<String>)> {
        (!self.missing.is_empty()).then(|| (self.generation, std::mem::take(&mut self.missing)))
    }

    /// Takes a `Rows` reply for `ids`; true when rows of the current generation landed (repaint).
    pub(super) fn landed(&mut self, generation: u64, ids: &[String], rows: Option<Vec<Track>>) -> bool {
        // `invalidate` already cleared the pending ids of an older generation.
        if generation != self.generation {
            return false;
        }
        for id in ids {
            self.pending.remove(id);
        }
        let Some(rows) = rows else { return false };
        let found: HashSet<&str> = rows.iter().map(|t| t.id.as_str()).collect();
        self.absent.extend(ids.iter().filter(|id| !found.contains(id.as_str())).cloned());
        if rows.is_empty() {
            return false;
        }
        self.remember(&rows);
        self.fresh = true;
        true
    }

    /// The catalog changed: cached rows are read again on next use. True when rows were shown since the last change.
    pub fn invalidate(&mut self) -> bool {
        self.generation += 1;
        self.absent.clear();
        // Queued ids not sent yet go out at the new generation.
        self.pending.clear();
        self.pending.extend(self.missing.iter().cloned());
        std::mem::take(&mut self.fresh)
    }
}
