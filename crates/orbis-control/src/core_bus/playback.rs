//! What the core plays now: the current and next track read from the catalog, the snapshot, and the background poll.

use super::{OrbisCore, TRACK_CACHE};
use crate::queue_ops::{UPCOMING, gapless_slot};
use orbis_types::{CoreEvent, CoreSnapshot, Track, VolumeMode};
use std::time::{Duration, Instant};

/// Tracks after the playing one whose analysis (waveform) is pushed to the front.
const ANALYZE_AHEAD: u64 = 5;

impl OrbisCore {
    /// The catalog's track `id`, from the cache of recent ones or the reader.
    pub(crate) fn track(&self, id: &str) -> Option<Track> {
        self.try_track(id).ok().flatten()
    }

    /// `track`, with a read error kept apart from "no such track".
    pub(crate) fn try_track(&self, id: &str) -> orbis_db::Result<Option<Track>> {
        let mut cache = self.track_cache.borrow_mut();
        let now = self.db.generation();
        if self.track_cache_at.replace(now) != now {
            cache.clear();
        }
        let hit = cache.iter().position(|t| t.id == id);
        let track = match hit.and_then(|i| cache.remove(i)) {
            Some(hit) => hit,
            None => match self.db.tracks(&[id.to_owned()])?.pop() {
                Some(t) => t,
                None => return Ok(None),
            },
        };
        cache.push_front(track.clone());
        cache.truncate(TRACK_CACHE);
        Ok(Some(track))
    }

    /// Drops the cached tracks after a write that may have changed rows (ingest, tag edits, removal, UI writes).
    pub(crate) fn forget_cached_tracks(&self) {
        self.track_cache.borrow_mut().clear();
    }

    /// For display and guards; what to play is decided with `queue_track_at` / `playable_from`, which keep read errors.
    pub(crate) fn current_track(&self) -> Option<Track> {
        self.queue_track_at(self.slot).ok().flatten()
    }

    pub(crate) fn snapshot(&self) -> CoreSnapshot {
        let cur = self.current_track();
        let ledger = cur.as_ref().map(|t| self.audio.build_ledger(t, &self.dsp, self.volume_mode, self.volume));
        let preview_active = self.preview_path.is_some();
        let elapsed = if preview_active { self.resume_elapsed.unwrap_or(0.0) } else { self.audio.elapsed() };
        CoreSnapshot {
            playing: self.playing,
            preview_active,
            elapsed,
            volume: self.volume,
            volume_mode: self.volume_mode,
            muted: self.muted,
            current_track: cur,
            // shortcut: the whole queue is still copied for the UI, which mirrors it until it reads windows (Task 4).
            slot: self.slot as usize,
            active_deck: self.active_deck.clone(),
            dsp: self.dsp.clone(),
            ledger,
            target: self.audio.current_target(),
            protocol: 2,
            queue_len: self.queue.len(),
            queue_rev: self.queue.rev(),
            upcoming: self.queue_ids(self.queue.window(self.slot + 1, UPCOMING)),
            remaining_secs: self.queue.remaining_secs(self.slot),
            queue_can_undo: self.queue.can_undo(),
            rejected: 0,
        }
    }

    pub(crate) fn sync_dsp(&self) {
        let lin = if self.muted {
            0.0
        } else if matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) {
            1.0
        } else {
            f64::from(self.volume) / 100.0
        };
        let lufs_db = self.current_track().and_then(|t| self.db.track_loudness_db(&t.id, self.dsp.loudness_norm)).unwrap_or(0.0);
        self.audio.update_dsp_full(self.dsp.clone(), lin, lufs_db, self.volume_mode, self.volume);
    }

    pub(crate) fn sync_now_playing(&self) {
        if let Some(cur) = self.current_track() {
            let elapsed = if self.preview_path.is_some() { self.resume_elapsed.unwrap_or(0.0) } else { self.audio.elapsed() };
            self.audio.update_now_playing(&cur, elapsed, self.playing);
        }
    }

    pub(crate) fn emit_state_and_ledger(&self) {
        self.sync_now_playing();
        let snap = self.snapshot();
        if let Some(ref l) = snap.ledger {
            self.emit(CoreEvent::LedgerUpdated(l.clone()));
        }
        self.emit(CoreEvent::StateChanged(snap));
    }

    pub(crate) fn preload_next_slot(&self) {
        // The engine plays a preview: a preloaded queue track would take over the output when the preview ends.
        if self.preview_path.is_some() {
            return;
        }
        self.prioritize_analysis();
        if let Ok(Some(tr)) = self.queue_track_at(self.slot + 1) {
            let same_album = self.current_track().is_some_and(|cur| cur.cluster_key() == tr.cluster_key());
            let loudness_db = self.db.track_loudness_db(&tr.id, self.dsp.loudness_norm).unwrap_or(0.0);
            self.audio.preload_next(tr.audio_path.clone(), tr.duration, same_album, loudness_db);
        } else {
            self.audio.clear_preload();
        }
    }

    /// Playing track and the next `ANALYZE_AHEAD` get their waveform (analysis) before everything else.
    fn prioritize_analysis(&self) {
        let tracks = (0..=ANALYZE_AHEAD).map_while(|i| self.queue_track_at(self.slot + i).ok().flatten()).map(|t| (t.id, t.audio_path)).collect();
        self.analyzer.prioritize(tracks);
    }

    pub(crate) fn poll_background(&mut self) {
        if self.device_watcher.take_changed() {
            self.handle_audio_device_hotplug();
        }
        if self.device_watcher.take_default_changed() {
            self.follow_system_default_output();
        }
        if self.audio.sync_hal_output() {
            self.emit_state_and_ledger();
        }
        if self.audio.take_load_failed() {
            if self.preview_path.is_some() {
                self.on_preview_load_failed();
            } else {
                self.playing = false;
                self.emit(CoreEvent::LoadFailed { message: "Could not decode or open audio file".into() });
                self.emit_state_and_ledger();
            }
        }
        // Named after the file the worker was reading, wherever the slot is now; a preview's failure stays silent.
        if let Some((path, error)) = self.audio.take_read_failed()
            && self.preview_path.as_ref() != Some(&path)
        {
            self.emit(CoreEvent::read_failed(&path, error));
        }
        if self.preview_path.is_none()
            && self.audio.take_gapless_advanced()
            && let Some(next) = gapless_slot(self.queue.len(), self.slot)
        {
            self.slot = next;
            // A read error leaves no loaded id: the next edit reloads the playing track rather than keep a wrong one.
            self.loaded_track_id = self.queue_id_at(self.slot).ok().flatten();
            self.sync_dsp();
            self.preload_next_slot();
            self.emit_state_and_ledger();
        } else if self.audio.take_ended() {
            if self.preview_path.is_some() {
                self.on_preview_ended();
            } else {
                self.playing = false;
                self.emit(CoreEvent::TrackEnded);
                self.emit_state_and_ledger();
            }
        }
        let disk_ev = self.watcher.as_ref().is_some_and(|w| w.take_volume_event());
        if disk_ev || self.last_reconcile.elapsed() >= Duration::from_secs(15) {
            self.last_reconcile = Instant::now();
            self.poll_watcher(disk_ev);
        }
        self.poll_library_jobs();
        self.poll_tag_job();
        self.poll_queue_save(false);
    }
}
