pub mod au_editor;
pub mod au_host;
mod coreaudio_ffi;
pub mod declick;
pub mod device_watcher;
pub mod devices;
pub mod disk_arb;
pub mod drain_barrier;
mod error;
pub mod hal_stream;
pub mod hog_and_rate;
pub mod system_hooks;

pub use au_editor::open_editor as open_au_editor;
pub use au_host::{AU_MAX_FRAMES, AuInstance, AuRender, list_effects as list_au_effects};
pub use declick::Declick;
pub use device_watcher::AudioDeviceWatcher;
pub use devices::{all_device_ids, default_output_target, find_output_by_uid, list_output_devices};
pub use disk_arb::DiskVolumeWatcher;
pub use drain_barrier::DrainBarrier;
pub use error::{Error, Result};
pub use hal_stream::{HalFormatKind, HalOutputStream, HalWordFrame, retry_start};
pub use hog_and_rate::{HogGuard, HogStatus, RateLockOutcome, lock_nominal_sample_rate};
pub use system_hooks::{NowPlayingMetadata, SleepAssertion, is_volume_online, update_now_playing};

use orbis_types::{AudioTargetInfo, ChainStage, IntegrityTier, StreamMode};

/// A pending nominal-rate lock, run outside the `MacAudioHal` lock so UI readers never wait on its polling.
pub struct RateLockJob {
    dev_id: u32,
    rate: u32,
    supported: Vec<u32>,
}

impl RateLockJob {
    pub fn run(&self) -> (u32, RateLockOutcome) {
        (self.dev_id, lock_nominal_sample_rate(self.dev_id, self.rate, &self.supported, hog_and_rate::RATE_LOCK_MAX_MS))
    }
}

/// Coordinates macOS CoreAudio Exclusive/Integer HAL, sample-rate locking, drain barrier, and IOKit sleep assertions.
pub struct MacAudioHal {
    pub target: AudioTargetInfo,
    pub exclusive_requested: bool,
    hog_guard: Option<HogGuard>,
    pub barrier: DrainBarrier,
    sleep_assertion: Option<SleepAssertion>,
    pub last_rate_lock: RateLockOutcome,
    /// Why the last exclusive (direct HAL) stream could not start; shown in the ledger's output stage.
    pub direct_error: Option<String>,
    /// `kAudioDevicePropertyTransportType` of `target`, read once per device (the ledger is rebuilt every frame).
    transport: u32,
    /// Output data source of `target` (`ispk` = built-in speaker), read alongside `transport`.
    data_source: u32,
}

impl MacAudioHal {
    pub fn open_default() -> Self {
        let target = default_output_target();
        let (transport, data_source) = transport_of(&target);
        let rate = target.nominal_rate;
        let delay = target.resync_delay_ms;
        Self {
            target,
            exclusive_requested: false,
            hog_guard: None,
            barrier: DrainBarrier::new(delay),
            sleep_assertion: None,
            last_rate_lock: RateLockOutcome::FallbackShared { requested: rate, actual: rate, reason: "shared output bus".into() },
            direct_error: None,
            transport,
            data_source,
        }
    }

    /// Targets the device with this CoreAudio UID; a device without a UID is never taken exclusive (so never DoP).
    pub fn select_target(&mut self, uid: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        if let Some(found) = devices::pick_by_uid(list_output_devices(), uid) {
            self.target = found;
        }
        let exclusive = exclusive && !self.target.uid.is_empty();
        self.exclusive_requested = exclusive;
        self.direct_error = None;
        (self.transport, self.data_source) = transport_of(&self.target);
        self.target.resync_delay_ms = resync_delay_ms.min(2_000);
        self.barrier.set_resync_delay_ms(self.target.resync_delay_ms);
        let dev_id = self.target.id.parse::<u32>().unwrap_or(0);
        self.hog_guard = None;
        let guard = HogGuard::acquire(dev_id, exclusive);
        self.target.exclusive_hog = guard.is_exclusive();
        self.hog_guard = Some(guard);
        self.target.clone()
    }

    /// DoP needs the user's per-device confirmation and real hog ownership (DoP must reach the DAC untouched).
    pub fn dop_allowed(&self) -> bool {
        self.target.exclusive_hog && self.target.dop_capable
    }

    /// Arms the drain barrier and returns the rate lock to run with no HAL lock held (it polls up to 5 s);
    /// hand its outcome to [`Self::finish_stream`]. Only an acquired hog may change the device's nominal rate:
    /// in shared mode that would retune every other app's output.
    pub fn begin_stream(&mut self, prev_rate: u32, next_rate: u32, prev_mode: StreamMode, next_mode: StreamMode) -> Option<RateLockJob> {
        // Shared output keeps the device rate and wire format whatever the track does: nothing to resync, no silence.
        if self.target.exclusive_hog {
            self.barrier.trigger_if_needed(prev_rate, next_rate, prev_mode, next_mode);
        }
        let dev_id = self.target.id.parse::<u32>().unwrap_or(0);
        (self.target.exclusive_hog && dev_id > 0).then(|| RateLockJob { dev_id, rate: next_rate, supported: self.target.supported_rates.clone() })
    }

    pub fn finish_stream(&mut self, next_rate: u32, outcome: Option<(u32, RateLockOutcome)>) {
        self.last_rate_lock = match outcome {
            // The device could have changed while the lock ran unlocked; never credit the new one with it.
            Some((dev_id, out)) if self.target.id == dev_id.to_string() && self.target.exclusive_hog => out,
            _ => RateLockOutcome::FallbackShared { requested: next_rate, actual: self.target.nominal_rate, reason: "CoreAudio shared bus".into() },
        };
        if let RateLockOutcome::LockedNative(r) = self.last_rate_lock {
            self.target.nominal_rate = r;
        }
    }

    pub fn set_playback_active(&mut self, active: bool) {
        if active {
            if self.sleep_assertion.is_none() {
                self.sleep_assertion = Some(SleepAssertion::acquire("Orbis Music Audio Playback"));
            }
        } else {
            self.sleep_assertion = None;
        }
    }

    /// Produces the authoritative output stage for the Fidelity Ledger using the live active stream rate.
    pub fn build_output_stage(&self, stream_mode: StreamMode, active_rate: u32) -> ChainStage {
        let native_locked = matches!(self.last_rate_lock, RateLockOutcome::LockedNative(_));
        let bit_perfect_out = self.target.exclusive_hog && native_locked && matches!(stream_mode, StreamMode::BitPerfectPcm | StreamMode::BitPerfectDoP);
        let mut tier = if bit_perfect_out { IntegrityTier::BitPerfect } else { IntegrityTier::SystemResampled };
        let mode_label = if bit_perfect_out {
            if stream_mode == StreamMode::BitPerfectDoP {
                "CoreAudio Exclusive DoP v1.1"
            } else if self.target.integer_mode {
                "CoreAudio Exclusive Integer"
            } else {
                "CoreAudio Exclusive"
            }
        } else {
            "CoreAudio Shared Bus"
        };
        let shown_rate = if active_rate >= 8_000 { active_rate } else { self.target.nominal_rate };
        let mut detail = format!("{mode_label} · {:.1} kHz · Resync {}ms", f64::from(shown_rate) / 1000.0, self.target.resync_delay_ms);
        if !bit_perfect_out
            && self.target.exclusive_hog
            && let Some(err) = &self.direct_error
        {
            detail.push_str(&format!(" · Exclusive start failed: {err}"));
        }
        if let Some((note, wireless_tier)) = wireless_note(self.transport) {
            detail = format!("{note} · {detail}");
            tier = tier.max(wireless_tier);
        }
        if is_builtin_speaker(self.transport, self.data_source) {
            detail.push_str(" · macOS applies its own speaker EQ and limiter after this stage");
        }
        ChainStage { icon: "speaker".into(), title: self.target.name.clone(), detail, tier }
    }
}

/// (transport type, output data source) four-char codes; zeros when unreadable.
fn transport_of(target: &AudioTargetInfo) -> (u32, u32) {
    #[cfg(target_os = "macos")]
    return target.id.parse::<u32>().map_or((0, 0), |id| (devices::ffi::read_transport_type(id), devices::ffi::read_output_data_source(id)));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = target;
        (0, 0)
    }
}

/// Wireless outputs re-encode after CoreAudio, so no setting in Orbis can make them bit-perfect.
fn wireless_note(transport: u32) -> Option<(&'static str, IntegrityTier)> {
    match &transport.to_be_bytes() {
        b"blue" | b"blea" => Some(("Bluetooth: macOS re-encodes to AAC or SBC (lossy, 48 kHz max) before it leaves the Mac", IntegrityTier::LossyDecoded)),
        b"airp" => Some((
            "AirPlay: macOS resamples and sends ALAC over the network (typically 44.1 kHz/16-bit); exclusive mode is not possible",
            IntegrityTier::SystemResampled,
        )),
        _ => None,
    }
}

/// Built-in speakers get Apple's speaker DSP after CoreAudio; the headphone jack does not. The device name is localized, so match codes.
fn is_builtin_speaker(transport: u32, data_source: u32) -> bool {
    &transport.to_be_bytes() == b"bltn" && &data_source.to_be_bytes() == b"ispk"
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod wireless_tests {
    use super::*;

    #[test]
    fn bluetooth_is_lossy_airplay_is_resampled_usb_is_untouched() {
        let code = |s: &[u8; 4]| u32::from_be_bytes(*s);
        assert_eq!(wireless_note(code(b"blue")).unwrap().1, IntegrityTier::LossyDecoded);
        assert_eq!(wireless_note(code(b"blea")).unwrap().1, IntegrityTier::LossyDecoded);
        assert_eq!(wireless_note(code(b"airp")).unwrap().1, IntegrityTier::SystemResampled);
        assert!(wireless_note(code(b"usb ")).is_none());
        assert!(wireless_note(0).is_none());
        assert!(is_builtin_speaker(code(b"bltn"), code(b"ispk")));
        assert!(!is_builtin_speaker(code(b"bltn"), code(b"hdpn")));
        assert!(!is_builtin_speaker(code(b"usb "), code(b"ispk")));
    }

    #[test]
    fn dop_needs_both_exclusive_and_consent_for_this_device() {
        let mut hal = MacAudioHal::open_default();
        for (exclusive, consent, dop) in [(false, false, false), (false, true, false), (true, false, false), (true, true, true)] {
            hal.target.exclusive_hog = exclusive;
            hal.target.dop_capable = consent;
            assert_eq!(hal.dop_allowed(), dop, "exclusive={exclusive} consent={consent}");
        }
    }
}
