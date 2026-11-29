use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{CoreEvent, DeviceAudioProfile};
use std::collections::HashSet;

/// Highest volume (%) a device without a saved profile starts at.
const NEW_DEVICE_VOLUME_CAP: u8 = 50;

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
            volume: Some(self.volume),
        };
        let _ = self.db.save_device_profile(profile);
    }

    pub(crate) fn restore_device_profile(&mut self, device_name: &str) -> bool {
        let Ok(Some(prof)) = self.db.get_device_profile(device_name) else {
            self.adopt_device_volume(None);
            self.sync_dsp();
            return false;
        };
        self.adopt_device_volume(Some(&prof));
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

    /// Takes the device's remembered volume; an unknown device (unknown sensitivity) is capped so a
    /// loud speaker volume never carries into fresh headphones.
    pub(crate) fn adopt_device_volume(&mut self, prof: Option<&DeviceAudioProfile>) {
        self.volume = match prof.and_then(|p| p.volume) {
            Some(v) => v.min(100),
            None => self.volume.min(NEW_DEVICE_VOLUME_CAP),
        };
    }

    /// Follows the macOS default output (Bluetooth / Sound menu) like Music.app does.
    pub(crate) fn follow_system_default_output(&mut self) {
        let name = orbis_audio::default_output_target().name;
        if self.output_pinned || name.trim().is_empty() || name.eq_ignore_ascii_case(&self.audio.device_name) {
            return;
        }
        // Pause like the disconnect path: the new device may have no saved profile, so the old volume would carry over.
        let was_playing = self.playing;
        self.playing = false;
        self.audio.set_playing(false);
        self.save_active_device_profile();
        if let Ok(info) = self.audio.switch_output(&name) {
            let _ = self.restore_device_profile(&info.name);
            self.reload_active_audio();
            self.sync_dsp();
            let suffix = if was_playing { " — playback paused" } else { "" };
            self.emit(CoreEvent::Toast { message: format!("Audio output switched to {}{suffix}", info.name) });
            self.emit_state_and_ledger();
        } else if was_playing {
            // Switch failed: still on the old device, so resume.
            self.playing = true;
            self.audio.set_playing(true);
        }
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
            // The pinned device is gone, so following the system default is fine again.
            self.output_pinned = false;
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

        // A DAC we already have a profile for was plugged in: move to it and bring back its EQ/volume,
        // the way the user left it. Unknown devices only get a toast.
        let active = self.audio.device_name.clone();
        if let Some(name) = pick_known_plugged(&newly_plugged, |n| self.db.get_device_profile(n).ok().flatten().is_some(), &active) {
            let was_playing = self.playing;
            self.playing = false;
            self.audio.set_playing(false);
            self.save_active_device_profile();
            if let Ok(info) = self.audio.switch_output(&name) {
                self.output_pinned = true;
                let _ = self.restore_device_profile(&info.name);
                self.reload_active_audio();
                self.sync_dsp();
                let suffix = if was_playing { " — playback paused" } else { "" };
                self.emit(CoreEvent::Toast { message: format!("Switched to {} — its EQ and volume profile restored{suffix}", info.name) });
                self.emit_state_and_ledger();
                return;
            } else if was_playing {
                self.playing = true;
                self.audio.set_playing(true);
            }
        }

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

/// First newly plugged device that has a saved profile and is not already the active output.
fn pick_known_plugged(newly: &[String], has_profile: impl Fn(&str) -> bool, active: &str) -> Option<String> {
    newly.iter().find(|n| !n.eq_ignore_ascii_case(active) && has_profile(n)).cloned()
}

#[cfg(test)]
mod tests {
    use super::pick_known_plugged;

    #[test]
    fn only_a_known_inactive_device_is_picked() {
        let newly = vec!["Hugo 2".to_string(), "AirPods".to_string()];
        let known = |n: &str| n == "Hugo 2";
        assert_eq!(pick_known_plugged(&newly, known, "MacBook Speakers").as_deref(), Some("Hugo 2"));
        assert_eq!(pick_known_plugged(&newly, |_| false, "MacBook Speakers"), None);
        assert_eq!(pick_known_plugged(&newly, known, "hugo 2"), None);
    }
}
