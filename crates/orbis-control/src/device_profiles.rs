use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{CoreEvent, DeviceAudioProfile};
use std::collections::HashSet;

impl OrbisCore {
    pub(crate) fn save_active_device_profile(&self) {
        let target = self.audio.current_target();
        let name = if target.name.trim().is_empty() {
            self.audio.device_name.clone()
        } else {
            target.name
        };
        if name.trim().is_empty() {
            return;
        }
        let profile = DeviceAudioProfile {
            device_name: name,
            exclusive_hog: target.exclusive_hog,
            resync_delay_ms: target.resync_delay_ms,
            volume_mode: self.volume_mode,
            dsp: Some(self.dsp.clone()),
        };
        let _ = self.db.save_device_profile(profile);
    }

    pub(crate) fn restore_device_profile(&mut self, device_name: &str) -> bool {
        let Ok(Some(prof)) = self.db.get_device_profile(device_name) else {
            return false;
        };
        let _ = self.audio.select_target(device_name, prof.exclusive_hog, prof.resync_delay_ms);
        self.volume_mode = prof.volume_mode;
        if let Some(mut cfg) = prof.dsp {
            enforce_safe_headroom(&mut cfg);
            if cfg.is_identity() || !self.is_dop_locked() {
                self.dsp = cfg;
            }
        }
        self.sync_dsp();
        true
    }

    pub(crate) fn handle_audio_device_hotplug(&mut self) {
        let targets = self.audio.list_targets();
        let live_names: HashSet<String> = targets.iter().map(|t| t.name.to_ascii_lowercase()).collect();
        let active_key = self.audio.device_name.to_ascii_lowercase();

        if !targets.is_empty() && !live_names.contains(&active_key) {
            let was_playing = self.playing;
            self.playing = false;
            self.audio.set_playing(false);
            let fallback = targets[0].name.clone();
            if self.audio.switch_output(&fallback).is_ok() {
                let _ = self.restore_device_profile(&fallback);
                if let Some(tr) = self.current_track().cloned() {
                    self.audio.load(tr.audio_path, self.audio.elapsed(), tr.duration, false);
                }
            }
            let suffix = if was_playing { " — playback paused safely" } else { "" };
            self.emit(CoreEvent::Toast {
                message: format!("Audio output disconnected; switched to {fallback}{suffix}"),
            });
            self.known_device_names = live_names;
            self.emit_state_and_ledger();
            return;
        }

        let newly_plugged: Vec<String> = targets
            .iter()
            .filter(|t| !self.known_device_names.contains(&t.name.to_ascii_lowercase()))
            .map(|t| t.name.clone())
            .collect();
        self.known_device_names = live_names;

        if !newly_plugged.is_empty() {
            for name in newly_plugged {
                let has_prof = self.db.get_device_profile(&name).ok().flatten().is_some();
                let msg = if has_prof {
                    format!("Audio device connected: {name} (saved profile ready)")
                } else {
                    format!("Audio device connected: {name}")
                };
                self.emit(CoreEvent::Toast { message: msg });
            }
            self.emit_state_and_ledger();
        }
    }
}
