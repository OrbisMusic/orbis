//! Commands that fill the queue: Play from a list or a query, play one track, Orbit Radio.

use super::{queue_read_failed, with_rejected};
use crate::core_bus::OrbisCore;
use orbis_analysis::OrbitIndex;
use orbis_db::queue_store::QueueEntry;
use orbis_types::{OrbisResponse, PlaybackPolicy, QueueFill};

impl OrbisCore {
    pub(crate) fn handle_play_track(&mut self, track_id: String, policy: PlaybackPolicy) -> OrbisResponse {
        let Some((_, row, dur)) = (match self.db.rows_for_ids(&[track_id]) {
            Ok(mut found) => found.pop(),
            Err(e) => return queue_read_failed(&e),
        }) else {
            return with_rejected(OrbisResponse::Snapshot(self.snapshot()), 1);
        };
        let entry = QueueEntry::new(row, dur);
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            self.queue.insert_next(entry, self.slot);
            self.preload_next_slot();
            self.emit_state_and_ledger();
            return OrbisResponse::Snapshot(self.snapshot());
        }
        if let Some(pos) = self.queue.position_of(row) {
            self.slot = pos;
        } else {
            self.queue.append(vec![entry]);
            self.slot = self.queue.len() - 1;
        }
        self.playing = true;
        if let Some(tr) = self.current_track() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, true);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn handle_orbit(&mut self, seed: String, limit: usize, policy: PlaybackPolicy) -> OrbisResponse {
        let seed_id = if seed.is_empty() {
            match self.queue_id_at(self.slot) {
                Ok(id) => id.unwrap_or_default(),
                Err(e) => return queue_read_failed(&e),
            }
        } else {
            seed
        };
        // Parsing every analysed track's vector is too slow per request at 300K tracks: rebuild only on change.
        let count = self.db.analysis_count().unwrap_or(0);
        let pairs = orbis_analysis::orbit_pairs(&self.db.play_history().unwrap_or_default());
        let cache = match self.orbit_cache.take() {
            Some(c) if c.0 == count && c.1 == pairs => c,
            _ => {
                let idx = OrbitIndex::build_personalized(self.db.list_tracks_with_embeddings().unwrap_or_default(), &pairs);
                (count, pairs, idx)
            }
        };
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let mut picks: Vec<String> = cache.2.nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        self.orbit_cache = Some(cache);
        // Fallback when tracks are still undergoing background analysis: match same genre/different track.
        if picks.is_empty() {
            let seed_genre = self.track(&seed_id).map(|t| t.primary_genre().to_string()).unwrap_or_default();
            if seed_genre.is_empty() {
                return OrbisResponse::Error { code: "orbit_no_seed".into(), message: "seed track is not analysed yet and has no genre to match".into() };
            }
            picks = self.library_tracks().filter(|t| t.id != seed_id && t.primary_genre().eq_ignore_ascii_case(&seed_genre)).take(cap).map(|t| t.id).collect();
        }
        let (entries, _) = match self.queue_entries(&picks) {
            Ok(found) => found,
            Err(e) => return queue_read_failed(&e),
        };
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            // Each lands at slot + 1, so the last pick goes in first.
            for entry in entries.into_iter().rev() {
                self.queue.insert_next(entry, self.slot);
            }
            self.preload_next_slot();
        } else if !entries.is_empty() {
            self.queue.replace(entries, None);
            self.slot = 0;
            self.playing = true;
            if let Some(tr) = self.current_track() {
                self.audio.load(tr.audio_path, 0.0, tr.duration, true);
                self.loaded_track_id = Some(tr.id);
                self.sync_dsp();
                self.preload_next_slot();
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    /// A new queue (`start_queue` / `start_shuffled_queue` / a page's Play): ids that are not in the library are
    /// dropped (and counted), and nothing valid leaves the queue alone. A seed shuffles with `pos` as the anchor that
    /// plays first.
    pub(crate) fn handle_replace_queue(&mut self, fill: QueueFill, autoplay: bool, start_sec: f64) -> OrbisResponse {
        let (entries, pos, seed, rejected) = match fill {
            QueueFill::Ids { ids, pos, shuffle_seed } => {
                let (entries, rejected) = match self.queue_entries(&ids) {
                    Ok(found) => found,
                    Err(e) => return queue_read_failed(&e),
                };
                (entries, pos, shuffle_seed, rejected)
            }
            QueueFill::Query { query, start_id, shuffle_seed } => {
                let entries = match self.db.fill_queue(&query, |_| true) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                let start_row = match start_id.map(|id| self.db.rows_for_ids(&[id])).transpose() {
                    Ok(found) => found.and_then(|mut f| f.pop()).map(|(_, row, _)| row),
                    Err(e) => return queue_read_failed(&e),
                };
                let at = start_row.and_then(|row| entries.iter().position(|e| e.row == row));
                let pos = match (at, shuffle_seed) {
                    (Some(p), _) => p as u64,
                    (None, Some(seed)) if !entries.is_empty() => seed % entries.len() as u64,
                    _ => 0,
                };
                (entries, pos, shuffle_seed, 0)
            }
        };
        let len = entries.len() as u64;
        if len == 0 {
            return with_rejected(OrbisResponse::Snapshot(self.snapshot()), rejected);
        }
        self.clear_preview_state();
        self.resume_elapsed = None;
        let pos = pos.min(len - 1);
        self.queue.replace(entries, seed.map(|s| (pos, s)));
        self.slot = if seed.is_some() { 0 } else { pos };
        self.playing = autoplay;
        with_rejected(self.load_current_at(start_sec, true), rejected)
    }
}
