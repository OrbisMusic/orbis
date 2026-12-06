use crate::AudioEngine;
use crate::worker::{AudioCmd, RingFrame, SharedTelemetry};
use crate::worker_helpers::ring_frames_for;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_audio_mac::{all_device_ids, find_output_by_uid, list_output_devices};
use orbis_types::AudioTargetInfo;
use rtrb::{Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Opens the shared output at the device default rate with a ring sized for that rate.
pub(super) fn open_cpal_stream(dev: &cpal::Device, tel_cb: Arc<SharedTelemetry>) -> Option<(cpal::Stream, u32, Producer<RingFrame>)> {
    let default_cfg = dev.default_output_config().ok()?;
    let device_rate = default_cfg.sample_rate().0;
    let (producer, mut consumer) = RingBuffer::<RingFrame>::new(ring_frames_for(device_rate));
    let out_channels = usize::from(default_cfg.channels()).max(1);
    let cfg = default_cfg.into();
    let stream = dev
        .build_output_stream(
            &cfg,
            move |data: &mut [f32], _| {
                let want_gen = tel_cb.active_gen.load(Ordering::Acquire);
                while let Ok((g, _)) = consumer.peek() {
                    if *g != want_gen {
                        let _ = consumer.pop();
                    } else {
                        break;
                    }
                }
                if !tel_cb.playing.load(Ordering::Relaxed) || tel_cb.hal_direct_active.load(Ordering::Acquire) {
                    data.fill(0.0);
                    return;
                }
                for frame in data.chunks_mut(out_channels) {
                    let [l, r] = loop {
                        match consumer.pop() {
                            Ok((g, pair)) if g == want_gen => break pair,
                            Ok(_) => continue,
                            Err(_) => break [0.0, 0.0],
                        }
                    };
                    if let Some(s0) = frame.get_mut(0) {
                        // A mono device keeps both channels instead of dropping the right one.
                        *s0 = if out_channels == 1 { 0.5 * (l + r) } else { l };
                    }
                    if let Some(s1) = frame.get_mut(1) {
                        *s1 = r;
                    }
                    for extra in frame.iter_mut().skip(2) {
                        *extra = 0.0;
                    }
                }
            },
            |_| {},
            None,
        )
        .ok()?;
    // A stream that never starts would play silence while the UI shows playback; report no output instead.
    if !orbis_audio_mac::retry_start(|| stream.play().is_ok()) {
        return None;
    }
    Some((stream, device_rate, producer))
}

impl AudioEngine {
    pub fn list_targets(&self) -> Vec<AudioTargetInfo> {
        list_output_devices()
    }
    pub fn live_device_rate(&self) -> u32 {
        self.telemetry.device_rate.load(Ordering::Acquire).max(8_000)
    }
    pub fn current_target(&self) -> AudioTargetInfo {
        let mut info = self.hal_state.read().map(|h| h.target.clone()).unwrap_or_default();
        info.nominal_rate = self.live_device_rate();
        info
    }
    /// Synchronizes shared `cpal` stream pause/play with Exclusive Direct HAL IOProc state.
    pub fn sync_hal_output(&mut self) -> bool {
        let direct = self.telemetry.hal_direct_active.load(Ordering::Acquire);
        self.device_rate = self.live_device_rate();
        if let Some(ref stream) = self._stream {
            if direct && !self.stream_paused {
                let _ = stream.pause();
                self.stream_paused = true;
            } else if !direct && self.stream_paused {
                let _ = stream.play();
                self.stream_paused = false;
            }
        }
        self.telemetry.hal_changed.swap(false, Ordering::AcqRel)
    }

    /// Re-targets the device with this CoreAudio UID (exclusive needs a UID).
    pub fn select_target(&mut self, uid: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        if exclusive
            && let Some(ref stream) = self._stream
            && !self.stream_paused
        {
            // Pause shared cpal IOProc first so CoreAudio allows non-mixable Integer Mode & Hog acquisition.
            let _ = stream.pause();
            self.stream_paused = true;
        }
        let info = self.hal_state.write().map(|mut h| h.select_target(uid, exclusive, resync_delay_ms)).unwrap_or_default();
        if !info.exclusive_hog
            && let Some(ref stream) = self._stream
            && self.stream_paused
        {
            let _ = stream.play();
            self.stream_paused = false;
        }
        self.device_rate = info.nominal_rate;
        self.send_cmd(AudioCmd::ConfigureHal);
        info
    }

    /// Opens the device with this CoreAudio UID; never resolves by display name (names repeat).
    pub fn switch_output(&mut self, uid: &str) -> Result<AudioTargetInfo, String> {
        let target = find_output_by_uid(uid).ok_or_else(|| format!("Output device not found: {uid}"))?;
        let before = all_device_ids();
        let devices: Vec<cpal::Device> = cpal::default_host().devices().map_err(|e| e.to_string())?.collect();
        let after = all_device_ids();
        let dev = cpal_index(&before, &after, devices.len(), &target.id)
            .map(|i| &devices[i])
            .ok_or_else(|| format!("Output device list changed, retry: {}", target.name))?;
        let actual_name = target.name.clone();
        let (stream, actual_rate, producer) =
            open_cpal_stream(dev, Arc::clone(&self.telemetry)).ok_or_else(|| format!("Could not open stream on {actual_name}"))?;
        let (exclusive, resync_delay_ms) = self.hal_state.read().map(|h| (h.target.exclusive_hog, h.target.resync_delay_ms)).unwrap_or((false, 50));
        if exclusive {
            // Pause shared cpal IOProc before acquiring Hog/Integer mode on the new DAC.
            let _ = stream.pause();
        }
        let mut info = self.hal_state.write().map(|mut h| h.select_target(&target.uid, exclusive, resync_delay_ms)).unwrap_or_default();
        let paused = info.exclusive_hog;
        if exclusive && !paused {
            let _ = stream.play();
        }
        info.name = actual_name.clone();
        info.nominal_rate = actual_rate;
        self.send_cmd(AudioCmd::SwapOutput { producer, device_rate: actual_rate, has_output: true });
        self._stream = Some(stream);
        self.stream_paused = paused;
        self.device_name = actual_name;
        self.device_rate = actual_rate;
        Ok(info)
    }
}

/// Index of the device with CoreAudio id `target_id` in cpal's list. cpal 0.15 hides the AudioObjectID
/// but enumerates `kAudioHardwarePropertyDevices` in order, so `ids[i]` is cpal's `devices[i]` when the
/// list read before and after cpal's own read is the same; otherwise nothing is opened.
fn cpal_index(before: &[u32], after: &[u32], cpal_len: usize, target_id: &str) -> Option<usize> {
    if before != after || before.len() != cpal_len {
        return None;
    }
    before.iter().position(|id| id.to_string() == target_id)
}

#[cfg(test)]
mod tests {
    use super::cpal_index;

    #[test]
    fn the_uid_target_maps_to_its_own_cpal_device_among_same_names() {
        // Ids 40 and 41 are two "USB Audio DAC"s; the UID resolved to 41, so cpal device 2 opens.
        let ids = [10, 40, 41];
        assert_eq!(cpal_index(&ids, &ids, 3, "41"), Some(2));
        assert_eq!(cpal_index(&ids, &ids, 3, "40"), Some(1));
        // The list changed between the reads: refuse instead of guessing.
        assert_eq!(cpal_index(&ids, &[10, 41], 3, "41"), None);
        assert_eq!(cpal_index(&ids, &ids, 2, "41"), None);
        assert_eq!(cpal_index(&ids, &ids, 3, "99"), None);
    }
}
