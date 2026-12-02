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
/// Catalog rows read per query when the core walks the whole library.
const LIBRARY_PAGE: u32 = 500;
/// Queue rows whose ids are read per query when looking for the next playable one (the window cap).
const LOOKUP_BATCH: u64 = 500;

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

/// The answer when the catalog could not be read: the queue and the slot are left as they were.
pub(crate) fn queue_read_failed(e: &orbis_db::Error) -> OrbisResponse {
    OrbisResponse::Error { code: "queue_read_failed".into(), message: e.to_string() }
}

/// `resp` carrying how many ids of an enqueue were left out (`CoreSnapshot::rejected`).
pub(crate) fn with_rejected(mut resp: OrbisResponse, rejected: u32) -> OrbisResponse {
    if let OrbisResponse::Snapshot(s) = &mut resp {
        s.rejected = rejected;
    }
    resp
}

impl OrbisCore {
    /// The id of the track at queue position `pos`; `None` past the end or when its row left the catalog. A read error
    /// is an error, never "gone".
    pub(crate) fn queue_id_at(&self, pos: u64) -> orbis_db::Result<Option<String>> {
        let Some(row) = self.queue.row_at(pos) else { return Ok(None) };
        Ok(self.db.ids_for_rows(&[row])?.pop().filter(|id| !id.is_empty()))
    }

    /// The catalog track at queue position `pos`.
    pub(crate) fn queue_track_at(&self, pos: u64) -> orbis_db::Result<Option<Track>> {
        match self.queue_id_at(pos)? {
            Some(id) => self.try_track(&id),
            None => Ok(None),
        }
    }

    /// The first position from `from` on whose row still maps to a catalog track, with the track: the current row
    /// alone first, then `LOOKUP_BATCH` rows per read (a row that left the catalog is skipped when reached).
    pub(crate) fn playable_from(&self, from: u64) -> orbis_db::Result<Option<(u64, Track)>> {
        let (mut start, mut batch) = (from, 1);
        while start < self.queue.len() {
            let rows: Vec<i64> = self.queue.window(start, batch).iter().map(|e| e.row).collect();
            for (i, id) in self.db.ids_for_rows(&rows)?.iter().enumerate() {
                if !id.is_empty()
                    && let Some(t) = self.try_track(id)?
                {
                    return Ok(Some((start + i as u64, t)));
                }
            }
            start += rows.len() as u64;
            batch = LOOKUP_BATCH;
        }
        Ok(None)
    }

    /// Every catalog track in row order, `LIBRARY_PAGE` per read; a failed read ends the walk.
    // shortcut: walks the whole catalog on the core thread (Orbit Radio's fallbacks), C6b bounds it to candidates.
    pub(crate) fn library_tracks(&self) -> impl Iterator<Item = Track> + '_ {
        let (mut after, mut page) = (Some(0_i64), Vec::new().into_iter());
        std::iter::from_fn(move || {
            loop {
                if let Some(t) = page.next() {
                    return Some(t);
                }
                let (tracks, last) = self.db.tracks_after(after?, LIBRARY_PAGE).ok()?;
                after = last;
                page = tracks.into_iter();
            }
        })
    }

    /// The ids of `entries`, aligned with them ("" for a row that left the catalog).
    pub(crate) fn queue_ids(&self, entries: &[QueueEntry]) -> Vec<String> {
        let rows: Vec<i64> = entries.iter().map(|e| e.row).collect();
        self.db.ids_for_rows(&rows).unwrap_or_default()
    }

    /// Queue entries for `ids`, in order with duplicates kept, and how many were rejected: ids without a catalog row
    /// (the catalog is the library). A read error rejects nothing: the caller answers `queue_read_failed`.
    pub(crate) fn queue_entries(&self, ids: &[String]) -> orbis_db::Result<(Vec<QueueEntry>, u32)> {
        if ids.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let found = self.db.rows_for_ids(ids)?;
        let entries: Vec<QueueEntry> = found.into_iter().map(|(_, row, dur)| QueueEntry::new(row, dur)).collect();
        let rejected = u32::try_from(ids.len().saturating_sub(entries.len())).unwrap_or(u32::MAX);
        Ok((entries, rejected))
    }
}
