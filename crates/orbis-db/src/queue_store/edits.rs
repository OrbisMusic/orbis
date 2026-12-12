//! Queue-page edits on `QueueModel` (today's Vec rules).

use super::model::{QueueModel, at};
use orbis_types::queue_rules::{dedupe_upcoming, reorder_slot};
use std::collections::HashSet;

impl QueueModel {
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

    /// Keeps the first copy of each row within `slot..`. Saves the undo itself, only when it removed something, so a
    /// no-op dedupe keeps the earlier undo (today's `dedupe_queue_upcoming`).
    pub fn dedupe_from(&mut self, slot: u64) -> bool {
        let start = at(slot).min(self.queue.len());
        let mut seen = HashSet::with_capacity(self.queue.len() - start);
        if self.queue[start..].iter().all(|e| seen.insert(e.row)) {
            return false;
        }
        let before = (self.queue.clone(), self.base.clone(), self.shuffled);
        dedupe_upcoming(&mut self.queue, start);
        self.undo = Some((before.0, before.1, before.2, slot));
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

    /// Library removal: drops the rows from both orders and returns the removed queue positions (ascending, as they were
    /// before the call) so the caller can fix the slot.
    pub fn remove_ids(&mut self, rows: &HashSet<i64>) -> Vec<u64> {
        let removed: Vec<u64> = self.queue.iter().enumerate().filter(|(_, e)| rows.contains(&e.row)).map(|(i, _)| i as u64).collect();
        let base_len = self.base.len();
        self.queue.retain(|e| !rows.contains(&e.row));
        self.base.retain(|r| !rows.contains(r));
        if !removed.is_empty() || self.base.len() != base_len {
            if let Some((ref mut uq, ref mut ub, _, ref mut uslot)) = self.undo {
                // The saved slot points into the saved queue: it moves back by the rows removed before it.
                let before = uq.iter().take(*uslot as usize).filter(|e| rows.contains(&e.row)).count() as u64;
                *uslot -= before;
                uq.retain(|e| !rows.contains(&e.row));
                ub.retain(|r| !rows.contains(r));
            }
            self.bump();
        }
        removed
    }

    /// One undo level, in memory only (as today).
    pub fn save_undo(&mut self, slot: u64) {
        self.undo = Some((self.queue.clone(), self.base.clone(), self.shuffled, slot));
    }

    /// Restores the saved orders and returns the saved slot, clamped like today's `undo_queue_change`.
    pub fn undo(&mut self) -> Option<u64> {
        let (queue, base, shuffled, slot) = self.undo.take()?;
        self.queue = queue;
        self.base = base;
        self.shuffled = shuffled;
        self.bump();
        Some(slot.min(self.len().saturating_sub(1)))
    }
}
