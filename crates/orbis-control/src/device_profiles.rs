use crate::core_bus::OrbisCore;
use crate::gear_profiles::enforce_safe_headroom;
use orbis_types::{AudioTargetInfo, CoreEvent, DeviceAudioProfile, VolumeMode};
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

    /// Restores the saved profile of the device the HAL now targets, looked up and re-selected by its UID.
    pub(crate) fn restore_device_profile(&mut self) -> bool {
        let uid = self.audio.current_target().uid;
        let Some(prof) = self.device_profile(&uid) else {
            self.adopt_device_start(None);
            self.sync_dsp();
            return false;
        };
        self.adopt_device_start(Some(&prof));
        let _ = self.audio.select_target(&uid, prof.exclusive_hog, prof.resync_delay_ms);
        self.adopt_device_dsp(prof.dsp);
        self.sync_dsp();
        true
    }

    /// Takes the device's remembered DSP chain (kept as is when none is saved), within the headroom and DoP rules.
    pub(crate) fn adopt_device_dsp(&mut self, dsp: Option<orbis_types::DspConfig>) {
        if let Some(mut cfg) = dsp {
            enforce_safe_headroom(&mut cfg);
            if cfg.is_identity() || !self.is_dop_locked() {
                self.dsp = cfg;
            }
        }
    }

    /// Takes the device's remembered volume and volume mode (see [`device_start`]).
    pub(crate) fn adopt_device_start(&mut self, prof: Option<&DeviceAudioProfile>) {
        (self.volume, self.volume_mode) = device_start(prof, self.volume);
    }

    /// Pauses, saves the old device, then applies device `uid`'s volume and mode BEFORE switching, so the
    /// old device's volume never plays on the new one. A failed switch keeps the lowered volume (safe side).
    /// Returns whether playback was running, for [`Self::resume_after_switch`].
    pub(crate) fn prepare_device_switch(&mut self, uid: &str) -> bool {
        let was_playing = self.playing;
        self.playing = false;
        self.audio.set_playing(false);
        self.save_active_device_profile();
        let prof = self.device_profile(uid);
        self.adopt_device_start(prof.as_ref());
        self.sync_dsp();
        was_playing
    }

    /// Call before `reload_active_audio`, which autoplays only when `playing` is set.
    pub(crate) fn resume_after_switch(&mut self, was_playing: bool) {
        if was_playing {
            self.playing = true;
            self.audio.set_playing(true);
        }
    }

    /// Follows the macOS default output (Bluetooth / Sound menu) like Music.app does.
    pub(crate) fn follow_system_default_output(&mut self) {
        let uid = orbis_audio::default_output_target().uid;
        if self.output_pinned || uid.trim().is_empty() || uid == self.audio.current_target().uid {
            return;
        }
        // Pause like the disconnect path: the new device may have no saved profile, so the old volume would carry over.
        let was_playing = self.prepare_device_switch(&uid);
        if let Ok(info) = self.audio.switch_output(&uid) {
            let _ = self.restore_device_profile();
            self.reload_active_audio();
            self.sync_dsp();
            let suffix = if was_playing { " — playback paused" } else { "" };
            self.emit(CoreEvent::Toast { message: format!("Audio output switched to {}{suffix}", info.name) });
            self.emit_state_and_ledger();
        } else {
            // Switch failed: still on the old device (at the lowered volume), so resume.
            self.resume_after_switch(was_playing);
        }
    }

    pub(crate) fn handle_audio_device_hotplug(&mut self) {
        let targets = self.audio.list_targets();
        let live_uids: HashSet<String> = targets.iter().filter(|t| !t.uid.is_empty()).map(|t| t.uid.clone()).collect();
        let active_uid = self.audio.current_target().uid;

        if !targets.is_empty() && !live_uids.contains(&active_uid) {
            let was_playing = self.playing;
            self.playing = false;
            self.audio.set_playing(false);
            let fallback = targets.iter().find(|t| !t.uid.is_empty());
            // The pinned device is gone, so following the system default is fine again.
            self.output_pinned = false;
            let switched = fallback.is_some_and(|fb| self.audio.switch_output(&fb.uid).is_ok());
            if switched {
                let _ = self.restore_device_profile();
                if let Some(tr) = self.current_track() {
                    self.audio.load(tr.audio_path, self.audio.elapsed(), tr.duration, false);
                }
            }
            let suffix = if was_playing { " — playback paused safely" } else { "" };
            let message = match fallback {
                Some(fb) if switched => format!("Audio output disconnected; switched to {}{suffix}", fb.name),
                _ => format!("Audio output disconnected{suffix}"),
            };
            self.emit(CoreEvent::Toast { message });
            self.known_device_uids = live_uids;
            self.emit_state_and_ledger();
            return;
        }

        // Unplugged and plugged back between two events: the UID is still listed but the device has a new id, so the open stream is dead.
        if let Some(live) = targets.iter().find(|t| !active_uid.is_empty() && t.uid == active_uid)
            && live.id != self.audio.current_target().id
        {
            let was_playing = self.prepare_device_switch(&active_uid);
            let switched = self.audio.switch_output(&active_uid).is_ok();
            if switched {
                let _ = self.restore_device_profile();
            }
            self.resume_after_switch(was_playing);
            if switched {
                self.reload_active_audio();
                self.emit(CoreEvent::Toast { message: "Audio output reconnected".into() });
            }
            self.known_device_uids = live_uids;
            self.emit_state_and_ledger();
            return;
        }

        let newly_plugged: Vec<&AudioTargetInfo> = targets.iter().filter(|t| !self.known_device_uids.contains(&t.uid)).collect();
        self.known_device_uids = live_uids;

        // A DAC we already have a profile for was plugged in: move to it and bring back its EQ/volume,
        // the way the user left it. Unknown devices only get a toast.
        if let Some(uid) = pick_known_plugged(&newly_plugged, |uid| self.device_profile(uid).is_some(), &active_uid) {
            let was_playing = self.prepare_device_switch(&uid);
            if let Ok(info) = self.audio.switch_output(&uid) {
                self.output_pinned = true;
                let _ = self.restore_device_profile();
                self.reload_active_audio();
                self.sync_dsp();
                let suffix = if was_playing { " — playback paused" } else { "" };
                self.emit(CoreEvent::Toast { message: format!("Switched to {} — its EQ and volume profile restored{suffix}", info.name) });
                self.emit_state_and_ledger();
                return;
            }
            self.resume_after_switch(was_playing);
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

/// Volume and mode a device starts at: its remembered ones, or for a device never used (no profile,
/// unknown sensitivity) the capped volume on the DSP path, since a Fixed/hardware mode carried over from
/// the last device would play it at full scale.
fn device_start(prof: Option<&DeviceAudioProfile>, volume: u8) -> (u8, VolumeMode) {
    match prof {
        Some(p) => (p.volume.map_or(volume.min(NEW_DEVICE_VOLUME_CAP), |v| v.min(100)), p.volume_mode),
        None => (volume.min(NEW_DEVICE_VOLUME_CAP), VolumeMode::Dsp64Bit),
    }
}

/// UID of the first newly plugged device that has a saved profile and is not the active output.
fn pick_known_plugged(newly: &[&AudioTargetInfo], has_profile: impl Fn(&str) -> bool, active_uid: &str) -> Option<String> {
    newly.iter().find(|t| !t.uid.is_empty() && t.uid != active_uid && has_profile(&t.uid)).map(|t| t.uid.clone())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{NEW_DEVICE_VOLUME_CAP, device_start, pick_known_plugged};
    use orbis_types::{AudioTargetInfo, DeviceAudioProfile, VolumeMode};

    fn dev(uid: &str, name: &str) -> AudioTargetInfo {
        AudioTargetInfo { uid: uid.into(), name: name.into(), ..Default::default() }
    }

    fn profile(uid: &str, volume: Option<u8>) -> DeviceAudioProfile {
        DeviceAudioProfile { device_uid: uid.into(), exclusive_hog: false, resync_delay_ms: 50, volume_mode: VolumeMode::Dsp64Bit, dsp: None, volume }
    }

    #[test]
    fn only_a_known_inactive_device_is_picked() {
        let live = [dev("hugo-uid", "Hugo 2"), dev("pods-uid", "AirPods")];
        let newly: Vec<&AudioTargetInfo> = live.iter().collect();
        let known = |u: &str| u == "hugo-uid";
        assert_eq!(pick_known_plugged(&newly, known, "mac-uid").as_deref(), Some("hugo-uid"));
        assert_eq!(pick_known_plugged(&newly, |_| false, "mac-uid"), None);
        assert_eq!(pick_known_plugged(&newly, known, "hugo-uid"), None);
    }

    #[test]
    fn uid_key_wins_two_devices_with_the_same_name_are_distinct() {
        let b = dev("dac-b", "USB Audio DAC");
        // dac-a's profile never answers for dac-b, and the name is never a key.
        assert_eq!(pick_known_plugged(&[&b], |u| u == "dac-a" || u == "USB Audio DAC", "mac-uid"), None);
        // dac-b's own profile picks dac-b by UID, even while dac-a with the same name is active.
        assert_eq!(pick_known_plugged(&[&b], |u| u == "dac-b", "dac-a").as_deref(), Some("dac-b"));
        // A device without a UID never has a profile.
        assert_eq!(pick_known_plugged(&[&dev("", "Cpal Device")], |_| true, "mac-uid"), None);
    }

    #[test]
    fn a_new_device_is_capped_at_half_when_first_used() {
        // DoP consent lives in its own store, not in the profile, so confirming DoP can never raise this.
        let dsp = VolumeMode::Dsp64Bit;
        assert_eq!(device_start(None, 90), (NEW_DEVICE_VOLUME_CAP, dsp));
        assert_eq!(device_start(None, 30), (30, dsp));
        assert_eq!(device_start(Some(&profile("dac", None)), 90), (NEW_DEVICE_VOLUME_CAP, dsp));
        assert_eq!(device_start(Some(&profile("dac", Some(80))), 20), (80, dsp));
        assert_eq!(device_start(Some(&profile("dac", Some(250))), 20), (100, dsp));
    }

    #[test]
    fn a_new_device_never_inherits_fixed_or_hardware_volume_mode() {
        // The previous device ran Fixed (lin = 1.0): a new device must still get the capped DSP volume.
        assert_eq!(device_start(None, 100), (NEW_DEVICE_VOLUME_CAP, VolumeMode::Dsp64Bit));
        // A device's own saved Fixed mode is its owner's choice and is kept.
        let fixed = DeviceAudioProfile { volume_mode: VolumeMode::Fixed, ..profile("dac", Some(40)) };
        assert_eq!(device_start(Some(&fixed), 100), (40, VolumeMode::Fixed));
    }
}
