//! Moving through the queue and the queue page's edits.

use super::{queue_read_failed, slot_after_removal, with_rejected};
use crate::core_bus::OrbisCore;
use orbis_types::{OrbisResponse, QueueEdit};
use std::collections::HashSet;

/// Rows whose track left the catalog that one step skips at most (each try is one lookup).
const STEP_SKIP: u64 = 256;

impl OrbisCore {
    pub(crate) fn step_queue(&mut self, delta: i64) -> OrbisResponse {
        let len = self.queue.len();
        if len == 0 {
            return OrbisResponse::Snapshot(self.snapshot());
        }
        let n = len as i64;
        let mut slot = (self.slot as i64 + delta).rem_euclid(n) as u64;
        // A row whose track left the catalog is skipped in the direction of travel; the queue itself does not change.
        // A read error keeps the slot where it was.
        for _ in 0..len.min(STEP_SKIP) {
            match self.queue_track_at(slot) {
                Ok(Some(_)) => break,
                Ok(None) => slot = (slot as i64 + delta.signum()).rem_euclid(n) as u64,
                Err(e) => return queue_read_failed(&e),
            }
        }
        self.slot = slot;
        if let Some(tr) = self.current_track() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, self.playing);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    /// Plays the row at `slot` from its start; an out-of-range slot changes nothing.
    pub(crate) fn handle_queue_jump(&mut self, slot: u64, autoplay: bool) -> OrbisResponse {
        if slot >= self.queue.len() {
            return OrbisResponse::Snapshot(self.snapshot());
        }
        self.clear_preview_state();
        self.resume_elapsed = None;
        self.slot = slot;
        self.playing = autoplay;
        self.load_current_at(0.0, true)
    }

    /// One queue-page edit with today's rules (`queue/ops.rs`): which edits save undo, how the slot follows,
    /// and reloading only when the current track changed.
    pub(crate) fn handle_queue_edit(&mut self, edit: QueueEdit) -> OrbisResponse {
        let (len, slot) = (self.queue.len(), self.slot);
        let mut rejected = 0;
        match edit {
            QueueEdit::Append { ids } => {
                let (entries, r) = match self.queue_entries(&ids) {
                    Ok(found) => found,
                    Err(e) => return queue_read_failed(&e),
                };
                rejected = r;
                self.queue.append(entries);
            }
            QueueEdit::AppendQuery { query } => match self.db.fill_queue(&query, |_| true) {
                Ok(entries) => self.queue.append(entries),
                Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
            },
            QueueEdit::InsertNext { id } => {
                let (entries, r) = match self.queue_entries(&[id]) {
                    Ok(found) => found,
                    Err(e) => return queue_read_failed(&e),
                };
                rejected = r;
                if let Some(entry) = entries.into_iter().next() {
                    if len == 0 {
                        self.queue.append(vec![entry]);
                        self.slot = 0;
                    } else {
                        self.queue.insert_next(entry, slot);
                    }
                }
            }
            QueueEdit::Move { from, to } => {
                if from > slot && to > slot && from < len && to < len {
                    self.queue.save_undo(slot);
                    self.queue.move_row(from, to);
                }
            }
            QueueEdit::CopyOrMoveNext { idx } => {
                if idx < len && idx != slot {
                    self.queue.save_undo(slot);
                    self.queue.copy_or_move_next(idx, slot);
                }
            }
            QueueEdit::Remove { mut positions } => {
                positions.retain(|&p| p < len);
                positions.sort_unstable_by(|a, b| b.cmp(a));
                positions.dedup();
                if !positions.is_empty() {
                    self.queue.save_undo(slot);
                    self.queue.remove_rows(&positions);
                    self.slot = slot_after_removal(len, slot, &positions);
                }
            }
            QueueEdit::RemoveIds { ids } => {
                let gone: HashSet<i64> = match self.db.rows_for_ids(&ids) {
                    Ok(found) => found.into_iter().map(|(_, row, _)| row).collect(),
                    Err(e) => return queue_read_failed(&e),
                };
                let positions = self.queue.remove_ids(&gone);
                self.slot = slot_after_removal(len, slot, &positions);
            }
            QueueEdit::AppendRadio { count } => {
                let seed = match self.queue_id_at(slot) {
                    Ok(seed) => seed,
                    Err(e) => return queue_read_failed(&e),
                };
                // The queue length moves the sample, so each append sees other tracks of the catalog.
                let picks = match self.radio_picks(seed.as_deref(), len, count as usize) {
                    Ok(picks) => picks,
                    Err(e) => return queue_read_failed(&e),
                };
                let (entries, _) = match self.queue_entries(&picks) {
                    Ok(found) => found,
                    Err(e) => return queue_read_failed(&e),
                };
                if !entries.is_empty() {
                    self.queue.save_undo(slot);
                    self.queue.append(entries);
                    if len == 0 {
                        self.slot = 0;
                        self.playing = true;
                    }
                }
            }
            QueueEdit::ClearUpcoming => {
                if slot + 1 < len {
                    self.queue.save_undo(slot);
                    self.queue.truncate_after(slot);
                }
            }
            QueueEdit::ClearHistory => {
                if slot > 0 && slot < len {
                    self.queue.save_undo(slot);
                    self.queue.drop_before(slot);
                    self.slot = 0;
                }
            }
            QueueEdit::ClearAll => {
                if len > 0 {
                    self.queue.save_undo(slot);
                    self.queue.clear();
                }
                self.slot = 0;
            }
            QueueEdit::Dedupe => {
                self.queue.dedupe_from(slot);
            }
            QueueEdit::Undo => {
                if let Some(s) = self.queue.undo() {
                    self.slot = s;
                }
            }
            QueueEdit::Reshuffle { seed } => {
                let current = self.queue.row_at(slot);
                self.queue.reshuffle(current, seed);
                self.slot = 0;
            }
            QueueEdit::Unshuffle => {
                let current = self.queue.row_at(slot);
                // A track queued twice: keep the same copy (the n-th), not always the first.
                let nth = current.map_or(0, |row| (0..slot).filter(|&i| self.queue.row_at(i) == Some(row)).count());
                self.queue.unshuffle();
                let queue = &self.queue;
                let found = current.and_then(|row| {
                    let mut copies = (0..queue.len()).filter(|&i| queue.row_at(i) == Some(row));
                    copies.nth(nth).or_else(|| (0..queue.len()).rev().find(|&i| queue.row_at(i) == Some(row)))
                });
                self.slot = found.unwrap_or(0);
            }
        }
        self.slot = self.slot.min(self.queue.len().saturating_sub(1));
        with_rejected(self.load_current_at(0.0, false), rejected)
    }

    /// Plays (or stops at) `slot`. Without `force`, an already-loaded current track keeps playing where it is and only
    /// the preload moves, so an edit around it has no audible gap; an empty queue stops.
    pub(crate) fn load_current_at(&mut self, start_sec: f64, force: bool) -> OrbisResponse {
        // A queued track that left the library is skipped when reached (the queue was fixed at Play); a read error stops
        // here with the slot and the playing track left as they are.
        let found = match self.playable_from(self.slot) {
            Ok(found) => found,
            Err(e) => {
                self.emit_state_and_ledger();
                return queue_read_failed(&e);
            }
        };
        // A preview owns the output: an edit only moves the slot, it never loads, pauses or preloads over the preview.
        if self.preview_path.is_some() && !force {
            if let Some((slot, _)) = &found {
                self.slot = *slot;
            }
            self.emit_state_and_ledger();
            return OrbisResponse::Snapshot(self.snapshot());
        }
        match found {
            Some((slot, tr)) => {
                self.slot = slot;
                if force || self.loaded_track_id.as_deref() != Some(tr.id.as_str()) {
                    self.audio.load(tr.audio_path, start_sec, tr.duration, self.playing);
                    self.loaded_track_id = Some(tr.id);
                    self.sync_dsp();
                } else {
                    self.audio.set_playing(self.playing);
                }
                self.preload_next_slot();
            }
            None => {
                self.playing = false;
                self.audio.set_playing(false);
                self.loaded_track_id = None;
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}
