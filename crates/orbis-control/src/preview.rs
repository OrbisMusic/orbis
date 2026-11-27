use crate::core_bus::OrbisCore;
use orbis_types::{CoreEvent, OrbisResponse};
use std::path::PathBuf;

const MAX_PREVIEW_FILE_BYTES: u64 = 8 * 1024 * 1024;

impl OrbisCore {
    /// Plays an isolated temporary preview file on the active audio engine without mutating queue or history.
    pub(crate) fn handle_preview_file(&mut self, path: String) -> OrbisResponse {
        if self.is_dop_locked() {
            return Self::dop_locked_error("dop_preview_locked", "online preview");
        }
        let file_path = PathBuf::from(path.trim());
        let Ok(meta) = std::fs::symlink_metadata(&file_path) else {
            return OrbisResponse::Error {
                code: "preview_not_found".into(),
                message: "Preview audio file not found".into(),
            };
        };
        if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > MAX_PREVIEW_FILE_BYTES {
            return OrbisResponse::Error {
                code: "invalid_preview_path".into(),
                message: "Preview path must be a regular audio file <= 8 MiB".into(),
            };
        }
        let in_cache = std::fs::canonicalize(&self.preview_cache_dir)
            .ok()
            .and_then(|root| std::fs::canonicalize(&file_path).ok().map(|p| p.starts_with(&root)))
            .unwrap_or(false);
        if !in_cache {
            return OrbisResponse::Error {
                code: "invalid_preview_path".into(),
                message: "Preview path must reside inside preview cache".into(),
            };
        }
        if self.preview_path.is_none() {
            self.resume_elapsed = Some(self.audio.elapsed());
        }
        self.playing = false;
        self.preview_path = Some(file_path.clone());
        self.audio.load(file_path, 0.0, 0.0, true);
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    /// Stops any active preview playback and leaves the main queue calmly paused at `resume_elapsed`.
    pub(crate) fn handle_stop_preview(&mut self) -> OrbisResponse {
        if self.preview_path.take().is_some() {
            self.audio.set_playing(false);
            self.loaded_track_id = None;
            self.emit(CoreEvent::PreviewEnded);
            self.emit_state_and_ledger();
        }
        OrbisResponse::Snapshot(self.snapshot())
    }

    /// Clears preview state before normal queue transport commands take over.
    pub(crate) fn clear_preview_state(&mut self) -> bool {
        if self.preview_path.take().is_some() {
            self.loaded_track_id = None;
            self.emit(CoreEvent::PreviewEnded);
            return true;
        }
        false
    }

    pub(crate) fn on_preview_ended(&mut self) {
        self.preview_path = None;
        self.loaded_track_id = None;
        self.emit(CoreEvent::PreviewEnded);
        self.emit_state_and_ledger();
    }

    pub(crate) fn on_preview_load_failed(&mut self) {
        self.preview_path = None;
        self.loaded_track_id = None;
        self.emit(CoreEvent::PreviewEnded);
        self.emit(CoreEvent::LoadFailed { message: "Could not decode or open preview audio".into() });
        self.emit_state_and_ledger();
    }

    pub(crate) fn reload_active_audio(&mut self) {
        if let Some(ref p) = self.preview_path {
            self.audio.load(p.clone(), self.audio.elapsed(), 0.0, true);
        } else if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, self.audio.elapsed(), tr.duration, self.playing);
        }
    }

    pub(crate) fn handle_seek(&mut self, seconds: f64) -> OrbisResponse {
        if self.clear_preview_state() {
            self.resume_elapsed = Some(seconds);
            if let Some(tr) = self.current_track().cloned() {
                self.audio.load(tr.audio_path, seconds, tr.duration, false);
                self.loaded_track_id = Some(tr.id);
            }
        } else {
            self.audio.seek(seconds);
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn sync_loaded_play_state(&mut self) {
        if self.playing
            && let Some(tr) = self.current_track().cloned()
            && self.loaded_track_id.as_deref() != Some(tr.id.as_str())
        {
            let start = self.resume_elapsed.take().unwrap_or(0.0);
            self.audio.load(tr.audio_path, start, tr.duration, true);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
            return;
        }
        self.audio.set_playing(self.playing);
    }
}
