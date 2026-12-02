use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{AudioTargetInfo, CoreEvent, DeviceAudioProfile};
use std::collections::HashSet;

/// Highest volume (%) a device without a saved profile starts at.
const NEW_DEVICE_VOLUME_CAP: u8 = 50;

impl OrbisCore {
    pub(crate) fn save_active_device_profile(&self) {
        let target = self.audio.current_target();
        // A device without a UID never gets a profile: it stays new (shared, no DoP, capped volume).
        if target.uid.trim().is_empty() {
            return;
        }
        let profile = DeviceAudioProfile {
            device_uid: target.uid,
            exclusive_hog: target.exclusive_hog,
            resync_delay_ms: target.resync_delay_ms,
            volume_mode: self.volume_mode,
            dsp: Some(self.dsp.clone()),
            volume: Some(self.volume),
        };
        let _ = self.db.save_device_profile(profile);
    }

    /// The saved profile for a CoreAudio device UID; never one for a device without a UID.
    pub(crate) fn device_profile(&self, uid: &str) -> Option<DeviceAudioProfile> {
        if uid.trim().is_empty() {
            return None;
        }
        self.db.get_device_profile(uid).ok().flatten()
    }

    /// Restores the profile of the device the HAL now targets (looked up by its UID); `device_name` re-selects it.
    pub(crate) fn restore_device_profile(&mut self, device_name: &str) -> bool {
        let Some(prof) = self.device_profile(&self.audio.current_target().uid) else {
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
        self.volume = device_volume(prof, self.volume);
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
            self.emit(CoreEvent::Toast { message: format!("Audio output disconnected; switched to {fallback}{suffix}") });
            self.known_device_names = live_names;
            self.emit_state_and_ledger();
            return;
        }

        let newly_plugged: Vec<&AudioTargetInfo> = targets.iter().filter(|t| !self.known_device_names.contains(&t.name.to_ascii_lowercase())).collect();
        self.known_device_names = live_names;

        // A DAC we already have a profile for was plugged in: move to it and bring back its EQ/volume,
        // the way the user left it. Unknown devices only get a toast.
        let active_uid = self.audio.current_target().uid;
        if let Some(name) = pick_known_plugged(&newly_plugged, &targets, |uid| self.device_profile(uid).is_some(), &active_uid) {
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
            for t in newly_plugged {
                let (name, has_prof) = (&t.name, self.device_profile(&t.uid).is_some());
                let msg = if has_prof { format!("Audio device connected: {name} (saved profile ready)") } else { format!("Audio device connected: {name}") };
                self.emit(CoreEvent::Toast { message: msg });
            }
            self.emit_state_and_ledger();
        }
    }
}

/// Remembered volume of a device; one never used before (no profile, unknown sensitivity) starts
/// capped so a loud speaker volume never carries into fresh headphones.
fn device_volume(prof: Option<&DeviceAudioProfile>, current: u8) -> u8 {
    match prof.and_then(|p| p.volume) {
        Some(v) => v.min(100),
        None => current.min(NEW_DEVICE_VOLUME_CAP),
    }
}

/// Name of the first newly plugged device whose UID has a saved profile and is not the active output.
/// Skipped when another live device shares its name: switching is by name and could open the wrong one.
fn pick_known_plugged(newly: &[&AudioTargetInfo], live: &[AudioTargetInfo], has_profile: impl Fn(&str) -> bool, active_uid: &str) -> Option<String> {
    let unique_name = |t: &AudioTargetInfo| live.iter().filter(|o| o.name.eq_ignore_ascii_case(&t.name)).count() == 1;
    newly.iter().find(|t| !t.uid.is_empty() && t.uid != active_uid && has_profile(&t.uid) && unique_name(t)).map(|t| t.name.clone())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{NEW_DEVICE_VOLUME_CAP, device_volume, pick_known_plugged};
    use orbis_types::{AudioTargetInfo, DeviceAudioProfile, VolumeMode};

    fn dev(uid: &str, name: &str) -> AudioTargetInfo {
        AudioTargetInfo { uid: uid.into(), name: name.into(), ..Default::default() }
    }

    fn profile(uid: &str, volume: Option<u8>) -> DeviceAudioProfile {
        DeviceAudioProfile { device_uid: uid.into(), exclusive_hog: false, resync_delay_ms: 50, volume_mode: VolumeMode::Dsp64Bit, dsp: None, volume }
    }

    #[test]
    fn only_a_known_inactive_device_is_picked() {
        let live = vec![dev("hugo-uid", "Hugo 2"), dev("pods-uid", "AirPods"), dev("mac-uid", "MacBook Speakers")];
        let newly: Vec<&AudioTargetInfo> = live[..2].iter().collect();
        let known = |u: &str| u == "hugo-uid";
        assert_eq!(pick_known_plugged(&newly, &live, known, "mac-uid").as_deref(), Some("Hugo 2"));
        assert_eq!(pick_known_plugged(&newly, &live, |_| false, "mac-uid"), None);
        assert_eq!(pick_known_plugged(&newly, &live, known, "hugo-uid"), None);
    }

    #[test]
    fn uid_key_wins_two_devices_with_the_same_name_are_distinct() {
        let live = vec![dev("dac-a", "USB Audio DAC"), dev("dac-b", "USB Audio DAC"), dev("mac-uid", "MacBook Speakers")];
        let newly: Vec<&AudioTargetInfo> = live[1..2].iter().collect();
        // dac-a's profile never answers for dac-b, and the name lookup is never consulted.
        assert_eq!(pick_known_plugged(&newly, &live, |u| u == "dac-a" || u == "USB Audio DAC", "mac-uid"), None);
        // Even dac-b's own profile does not auto-switch while its name is ambiguous.
        assert_eq!(pick_known_plugged(&newly, &live, |u| u == "dac-b", "mac-uid"), None);
        // A device without a UID never has a profile.
        let no_uid = [dev("", "Cpal Device")];
        assert_eq!(pick_known_plugged(&[&no_uid[0]], &no_uid, |_| true, "mac-uid"), None);
    }

    #[test]
    fn a_new_device_is_capped_at_half_when_first_used() {
        // DoP consent lives in its own store, not in the profile, so confirming DoP can never raise this.
        assert_eq!(device_volume(None, 90), NEW_DEVICE_VOLUME_CAP);
        assert_eq!(device_volume(None, 30), 30);
        assert_eq!(device_volume(Some(&profile("dac", None)), 90), NEW_DEVICE_VOLUME_CAP);
        assert_eq!(device_volume(Some(&profile("dac", Some(80))), 20), 80);
        assert_eq!(device_volume(Some(&profile("dac", Some(250))), 20), 100);
    }
}
