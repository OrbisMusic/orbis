pub mod au_editor;
pub mod au_host;
mod coreaudio_ffi;
pub mod device_watcher;
pub mod devices;
pub mod disk_arb;
pub mod drain_barrier;
pub mod hal_stream;
pub mod hog_and_rate;
pub mod system_hooks;

pub use au_editor::open_editor as open_au_editor;
pub use au_host::{AU_MAX_FRAMES, AuInstance, AuRender, list_effects as list_au_effects};
pub use device_watcher::AudioDeviceWatcher;
pub use devices::{default_output_target, list_output_devices};
pub use disk_arb::DiskVolumeWatcher;
pub use drain_barrier::DrainBarrier;
pub use hal_stream::{HalFormatKind, HalOutputStream, HalWordFrame};
pub use hog_and_rate::{HogGuard, HogStatus, RateLockOutcome, lock_nominal_sample_rate};
pub use system_hooks::{NowPlayingMetadata, SleepAssertion, is_volume_online, update_now_playing};

use orbis_types::{AudioTargetInfo, ChainStage, IntegrityTier, StreamMode};

/// Coordinates macOS CoreAudio Exclusive/Integer HAL, sample-rate locking, drain barrier, and IOKit sleep assertions.
pub struct MacAudioHal {
    pub target: AudioTargetInfo,
    pub exclusive_requested: bool,
    hog_guard: Option<HogGuard>,
    pub barrier: DrainBarrier,
    sleep_assertion: Option<SleepAssertion>,
    pub last_rate_lock: RateLockOutcome,
}

impl MacAudioHal {
    pub fn open_default() -> Self {
        let target = default_output_target();
        let rate = target.nominal_rate;
        let delay = target.resync_delay_ms;
        Self {
            target,
            exclusive_requested: false,
            hog_guard: None,
            barrier: DrainBarrier::new(delay),
            sleep_assertion: None,
            last_rate_lock: RateLockOutcome::FallbackShared {
                requested: rate,
                actual: rate,
                reason: "shared output bus".into(),
            },
        }
    }

    pub fn select_target(&mut self, name_or_id: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        let devices = list_output_devices();
        if let Some(found) = devices.into_iter().find(|d| {
            d.id == name_or_id || d.name.eq_ignore_ascii_case(name_or_id)
        }) {
            self.target = found;
        }
        self.exclusive_requested = exclusive;
        self.target.resync_delay_ms = resync_delay_ms.min(2_000);
        self.barrier.set_resync_delay_ms(self.target.resync_delay_ms);
        let dev_id = self.target.id.parse::<u32>().unwrap_or(0);
        self.hog_guard = None;
        let guard = HogGuard::acquire(dev_id, exclusive);
        self.target.exclusive_hog = guard.is_exclusive();
        self.hog_guard = Some(guard);
        self.target.clone()
    }

    pub fn prepare_stream(
        &mut self,
        prev_rate: u32,
        next_rate: u32,
        prev_mode: StreamMode,
        next_mode: StreamMode,
    ) -> usize {
        let frames = self.barrier.trigger_if_needed(prev_rate, next_rate, prev_mode, next_mode);
        let dev_id = self.target.id.parse::<u32>().unwrap_or(0);
        if self.exclusive_requested && dev_id > 0 {
            self.last_rate_lock = lock_nominal_sample_rate(
                dev_id,
                next_rate,
                &self.target.supported_rates,
                1_500,
            );
            if let RateLockOutcome::LockedNative(r) = self.last_rate_lock {
                self.target.nominal_rate = r;
            }
        } else {
            self.last_rate_lock = RateLockOutcome::FallbackShared {
                requested: next_rate,
                actual: self.target.nominal_rate,
                reason: "CoreAudio shared bus".into(),
            };
        }
        frames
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
        let bit_perfect_out = self.target.exclusive_hog
            && native_locked
            && matches!(stream_mode, StreamMode::BitPerfectPcm | StreamMode::BitPerfectDoP);
        let tier = if bit_perfect_out {
            IntegrityTier::BitPerfect
        } else {
            IntegrityTier::SystemResampled
        };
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
        ChainStage {
            icon: "speaker".into(),
            title: self.target.name.clone(),
            detail: format!(
                "{mode_label} · {:.1} kHz · Resync {}ms",
                f64::from(shown_rate) / 1000.0,
                self.target.resync_delay_ms
            ),
            tier,
        }
    }
}
