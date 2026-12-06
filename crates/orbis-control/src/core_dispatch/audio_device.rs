use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{CoreEvent, DspConfig, OrbisResponse, VolumeMode};
use std::path::PathBuf;

impl OrbisCore {
    pub(super) fn handle_set_volume_mode(&mut self, mode: VolumeMode) -> OrbisResponse {
        if self.muted && self.current_track().is_some_and(|t| t.is_dsd) && matches!(mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) {
            return Self::dop_locked_error("dop_volume_locked", "Fixed/Hardware mode while muted");
        }
        let changed = self.volume_mode != mode;
        self.volume_mode = mode;
        self.sync_dsp();
        if changed {
            self.save_active_device_profile();
            self.emit_state_and_ledger();
        }
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(super) fn handle_set_mute(&mut self, muted: bool) -> OrbisResponse {
        if muted && self.is_dop_locked() {
            return Self::dop_locked_error("dop_volume_locked", "software mute");
        }
        self.muted = muted;
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(super) fn handle_apply_dsp(&mut self, mut config: DspConfig) -> OrbisResponse {
        enforce_safe_headroom(&mut config);
        if !config.is_identity() && self.is_dop_locked() {
            return Self::dop_locked_error("dop_dsp_locked", "DSP processing");
        }
        if self.dsp == config {
            return OrbisResponse::Snapshot(self.snapshot());
        }
        let rate_changed = self.dsp.upsample_mode != config.upsample_mode || self.dsp.dsd_modulator != config.dsd_modulator;
        self.dsp = config;
        self.sync_dsp();
        if rate_changed {
            self.reload_active_audio();
        }
        self.save_active_device_profile();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(super) fn handle_apply_gear_profile(&mut self, profile_id: String) -> OrbisResponse {
        let Some(mut gp) = self.gear.get(&profile_id).cloned() else {
            return OrbisResponse::Error { code: "not_found".into(), message: format!("unknown gear profile: {profile_id}") };
        };
        enforce_safe_headroom(&mut gp.dsp);
        if !gp.dsp.is_identity() && self.is_dop_locked() {
            return Self::dop_locked_error("dop_dsp_locked", "gear profile DSP");
        }
        self.dsp = gp.dsp;
        self.sync_dsp();
        self.save_active_device_profile();
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(super) fn handle_load_ir(&mut self, path: Option<String>) -> OrbisResponse {
        match path {
            Some(p) if !p.trim().is_empty() => {
                if self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "convolution IR");
                }
                let candidate = PathBuf::from(p.trim());
                let valid_ext =
                    candidate.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "wav" | "flac" | "aif" | "aiff"));
                let valid_file = std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_file() && m.len() <= 32 * 1024 * 1024);
                if !valid_ext || !valid_file {
                    return OrbisResponse::Error {
                        code: "invalid_ir_path".into(),
                        message: "IR path must be an existing regular WAV/FLAC/AIFF file <= 32 MiB".into(),
                    };
                }
                self.audio.load_ir(candidate);
                OrbisResponse::Ok { message: "loaded impulse response".into() }
            }
            _ => {
                self.audio.clear_ir();
                OrbisResponse::Ok { message: "cleared impulse response".into() }
            }
        }
    }

    pub(super) fn handle_select_target(&mut self, uid: String, exclusive: bool, resync_delay_ms: u16) -> OrbisResponse {
        let mut was_playing = self.playing;
        if uid != self.audio.current_target().uid {
            was_playing = self.prepare_device_switch(&uid);
            if let Err(message) = self.audio.switch_output(&uid) {
                // Still on the old device: never retarget the HAL or save its volume under the new UID.
                self.resume_after_switch(was_playing);
                return OrbisResponse::Error { code: "output_switch_failed".into(), message };
            }
            // The new device's own EQ, so the save below keeps it instead of writing the old device's chain under the new UID.
            let saved = self.device_profile(&uid).and_then(|p| p.dsp);
            self.adopt_device_dsp(saved);
        }
        self.output_pinned = true;
        let info = self.audio.select_target(&uid, exclusive, resync_delay_ms);
        self.save_active_device_profile();
        self.resume_after_switch(was_playing);
        self.reload_active_audio();
        self.sync_dsp();
        self.emit_state_and_ledger();
        OrbisResponse::Targets(vec![info])
    }

    pub(super) fn handle_switch_output(&mut self, uid: String) -> OrbisResponse {
        let was_playing = self.prepare_device_switch(&uid);
        let switched = self.audio.switch_output(&uid);
        self.resume_after_switch(was_playing);
        match switched {
            Ok(mut info) => {
                self.output_pinned = true;
                if self.restore_device_profile() {
                    info = self.audio.current_target();
                    self.emit(CoreEvent::Toast { message: format!("Restored audio profile for {}", info.name) });
                }
                self.reload_active_audio();
                self.sync_dsp();
                self.emit_state_and_ledger();
                OrbisResponse::Targets(vec![info])
            }
            Err(message) => OrbisResponse::Error { code: "output_switch_failed".into(), message },
        }
    }
}
