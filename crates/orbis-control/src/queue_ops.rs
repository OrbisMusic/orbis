use crate::core_bus::OrbisCore;
use orbis_analysis::OrbitIndex;
use orbis_types::{OrbisResponse, PlaybackPolicy};

impl OrbisCore {
    pub(crate) fn step_queue(&mut self, delta: isize) -> OrbisResponse {
        if self.queue.is_empty() { return OrbisResponse::Snapshot(self.snapshot()); }
        let len = self.queue.len() as isize;
        self.slot = (self.slot as isize + delta).rem_euclid(len) as usize;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, self.playing);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn handle_play_track(&mut self, track_id: String, policy: PlaybackPolicy) -> OrbisResponse {
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let insert_at = (self.slot + 1).min(self.queue.len());
            self.queue.insert(insert_at, track_id);
            self.preload_next_slot();
            self.emit_state_and_ledger();
            return OrbisResponse::Snapshot(self.snapshot());
        }
        if let Some(pos) = self.queue.iter().position(|id| id == &track_id) { self.slot = pos; }
        else { self.queue.push(track_id); self.slot = self.queue.len() - 1; }
        self.playing = true;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, true);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn handle_orbit(&mut self, seed: String, limit: usize, policy: PlaybackPolicy) -> OrbisResponse {
        let seed_id = if seed.is_empty() { self.queue.get(self.slot).cloned().unwrap_or_default() } else { seed };
        let rows = self.db.list_tracks_with_embeddings().unwrap_or_default();
        let pairs = orbis_analysis::orbit_pairs(&self.db.play_history().unwrap_or_default());
        let idx = OrbitIndex::build_personalized(rows, &pairs);
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let mut picks: Vec<String> = idx.nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        // Fallback when tracks are still undergoing background analysis: match same genre/different track.
        if picks.is_empty() {
            let seed_genre = self.tracks.iter().find(|t| t.id == seed_id).map(|t| t.primary_genre().to_string()).unwrap_or_default();
            picks = self
                .tracks
                .iter()
                .filter(|t| t.id != seed_id && (seed_genre.is_empty() || t.primary_genre().eq_ignore_ascii_case(&seed_genre)))
                .take(cap)
                .map(|t| t.id.clone())
                .collect();
        }
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let at = (self.slot + 1).min(self.queue.len());
            self.queue.splice(at..at, picks);
            self.preload_next_slot();
        } else if !picks.is_empty() {
            self.queue = picks;
            self.slot = 0;
            self.playing = true;
            if let Some(tr) = self.current_track().cloned() {
                self.audio.load(tr.audio_path, 0.0, tr.duration, true);
                self.loaded_track_id = Some(tr.id);
                self.sync_dsp();
                self.preload_next_slot();
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}
