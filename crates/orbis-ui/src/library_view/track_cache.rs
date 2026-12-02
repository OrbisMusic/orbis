//! Catalog rows looked up by track id, capped at `MAX_TRACKS`; misses of one frame go out as one `Rows` read.

use super::lru::Lru;
use orbis_types::{QueryHandle, Track};
use std::collections::HashSet;

/// Rows kept (million-track spec).
pub const MAX_TRACKS: usize = 5_000;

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
    pub(super) queries: QueryHandle,
}

impl TrackCache {
    pub fn new(queries: QueryHandle) -> Self {
        Self { rows: Lru::new(MAX_TRACKS), pending: HashSet::new(), missing: Vec::new(), generation: 0, fresh: false, queries }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// The row read last for `id` (possibly before the last change, until its refresh lands).
    pub(super) fn cached(&self, id: &str) -> Option<&Track> {
        self.rows.get(id).map(|(_, t)| t)
    }

    /// Marks `id` used and queues a read when it is missing or older than the last change; true when the queue was empty
    /// (the caller schedules one flush).
    pub(super) fn queue(&mut self, id: &str) -> bool {
        let generation = self.generation;
        let current = self.rows.touch(id).is_some_and(|(read_at, _)| *read_at == generation);
        if current || self.pending.contains(id) {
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
        let Some(rows) = rows.filter(|r| !r.is_empty()) else { return false };
        for t in rows {
            self.rows.insert(t.id.clone(), (generation, t));
        }
        self.rows.evict(|_| false);
        self.fresh = true;
        true
    }

    /// The catalog changed: cached rows are read again on next use. True when rows were shown since the last change.
    pub fn invalidate(&mut self) -> bool {
        self.generation += 1;
        // Queued ids not sent yet go out at the new generation.
        self.pending.clear();
        self.pending.extend(self.missing.iter().cloned());
        std::mem::take(&mut self.fresh)
    }
}
