//! The core's play queue: catalog rows in a `QueueModel` (R11). Ids are resolved only at the edges (commands in,
//! windows and the `upcoming` snapshot out), one batch query each.

mod edits;
mod fill;
mod save;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use crate::core_bus::OrbisCore;
use orbis_db::queue_store::QueueEntry;
use orbis_types::{OrbisResponse, Track};

pub(crate) use save::{QueueSaver, restore_queue};

/// Ids after the slot that every snapshot carries.
pub(crate) const UPCOMING: u64 = 50;

/// The slot the engine moved to on its own after a gapless transition; None at the end (the UI's `move_track` decides).
pub(crate) fn gapless_slot(len: u64, slot: u64) -> Option<u64> {
    (slot + 1 < len).then_some(slot + 1)
}

/// `remove_slot`'s rule for the slot after rows at `positions` (old positions, any order) are removed from `len` rows.
pub(crate) fn slot_after_removal(len: u64, slot: u64, positions: &[u64]) -> u64 {
    let mut desc: Vec<u64> = positions.iter().copied().filter(|&p| p < len).collect();
    desc.sort_unstable_by(|a, b| b.cmp(a));
    desc.dedup();
    let (mut left, mut s) = (len, slot);
    for p in desc {
        left -= 1;
        if left == 0 {
            s = 0
        } else if p < s {
            s -= 1
        } else if s >= left {
            s = left - 1
        }
    }
    s
}

/// `resp` carrying how many ids of an enqueue were left out (`CoreSnapshot::rejected`).
pub(crate) fn with_rejected(mut resp: OrbisResponse, rejected: u32) -> OrbisResponse {
    if let OrbisResponse::Snapshot(s) = &mut resp {
        s.rejected = rejected;
    }
    resp
}

impl OrbisCore {
    /// The id of the track at queue position `pos`; `None` past the end or when its row left the catalog.
    pub(crate) fn queue_id_at(&self, pos: u64) -> Option<String> {
        let row = self.queue.row_at(pos)?;
        self.db.ids_for_rows(&[row]).ok()?.pop().filter(|id| !id.is_empty())
    }

    /// The library track at queue position `pos`.
    pub(crate) fn queue_track_at(&self, pos: u64) -> Option<&Track> {
        let id = self.queue_id_at(pos)?;
        self.track(&id)
    }

    /// The ids of `entries`, aligned with them ("" for a row that left the catalog).
    pub(crate) fn queue_ids(&self, entries: &[QueueEntry]) -> Vec<String> {
        let rows: Vec<i64> = entries.iter().map(|e| e.row).collect();
        self.db.ids_for_rows(&rows).unwrap_or_default()
    }

    /// Queue entries for `ids`, in order with duplicates kept, and how many were rejected: ids without a catalog row
    /// and, with `library_only`, ids the core's library does not hold.
    pub(crate) fn queue_entries(&self, ids: &[String], library_only: bool) -> (Vec<QueueEntry>, u32) {
        if ids.is_empty() {
            return (Vec::new(), 0);
        }
        let found = self.db.rows_for_ids(ids).unwrap_or_default();
        let entries: Vec<QueueEntry> = found
            .into_iter()
            .filter(|(id, ..)| !library_only || self.track_index.contains_key(id))
            .map(|(_, row, dur)| QueueEntry::new(row, dur))
            .collect();
        let rejected = u32::try_from(ids.len().saturating_sub(entries.len())).unwrap_or(u32::MAX);
        (entries, rejected)
    }
}
