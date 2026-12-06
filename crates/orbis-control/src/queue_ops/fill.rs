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
        // An index over a bounded sample around the seed, built per request and dropped: never every embedding. The
        // listening pairs' tracks join the sample so the learned weights see them.
        let pairs = orbis_analysis::orbit_pairs(&self.db.play_history().unwrap_or_default());
        let also: Vec<&str> = pairs.iter().flat_map(|(a, b, _)| [a.as_str(), b.as_str()]).collect();
        let rows = self.db.orbit_candidates(&seed_id, &also, orbis_db::ORBIT_CANDIDATES).unwrap_or_default();
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let mut picks: Vec<String> = OrbitIndex::build_personalized(rows, &pairs).nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        // Fallback when tracks are still undergoing background analysis: match same genre/different track.
        if picks.is_empty() {
            let seed_genre = self.track(&seed_id).map(|t| t.primary_genre().to_string()).unwrap_or_default();
            if seed_genre.is_empty() {
                return OrbisResponse::Error { code: "orbit_no_seed".into(), message: "seed track is not analysed yet and has no genre to match".into() };
            }
            let found = match self.db.radio_candidates(&seed_id, 0, orbis_db::ORBIT_CANDIDATES) {
                Ok(found) => found,
                Err(e) => return queue_read_failed(&e),
            };
            let same_genre = found.into_iter().map(|(_, t)| t).filter(|t| t.id != seed_id && t.primary_genre().eq_ignore_ascii_case(&seed_genre));
            picks = same_genre.take(cap).map(|t| t.id).collect();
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
                // `pos` indexes `ids`: ids the catalog lost before it no longer take a slot, so the same track must still start.
                let dropped_before = if rejected > 0 { self.queue_entries(&ids[..(pos as usize).min(ids.len())]).map_or(0, |(_, r)| u64::from(r)) } else { 0 };
                (entries, pos.saturating_sub(dropped_before), shuffle_seed, rejected)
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
            QueueFill::Artists { query, from_start, shuffle_seed } => {
                let entries = match self.db.fill_queue_artists(&query, |_| true) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                let pos = match shuffle_seed {
                    Some(seed) if !from_start && !entries.is_empty() => seed % entries.len() as u64,
                    _ => 0,
                };
                (entries, pos, shuffle_seed, 0)
            }
            QueueFill::Composers { query, key, from_start, shuffle_seed } => {
                let entries = match self.db.fill_queue_composers(&query, key.as_deref(), |_| true) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                let pos = match shuffle_seed {
                    Some(seed) if !from_start && !entries.is_empty() => seed % entries.len() as u64,
                    _ => 0,
                };
                (entries, pos, shuffle_seed, 0)
            }
            QueueFill::Compositions { query, pinned, work_shuffle, only, shuffle_seed } => {
                let entries = match self.db.fill_queue_compositions(&query, &pinned, work_shuffle, only.as_deref(), |_| true) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                (entries, 0, shuffle_seed, 0)
            }
            QueueFill::Albums { query, from_start, shuffle_seed } => {
                let entries = match self.db.fill_queue_albums(&query, |_| true) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                let pos = match shuffle_seed {
                    Some(seed) if !from_start && !entries.is_empty() => seed % entries.len() as u64,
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
