// Sets CoreAudio hog mode, nominal rate and physical format.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HogStatus {
    Acquired,
    DebugBypassed,
    Failed(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLockOutcome {
    LockedNative(u32),
    FallbackShared { requested: u32, actual: u32, reason: String },
}

/// RAII CoreAudio HogMode guard. Refuses invalid `device_id == 0` or when `ORBIS_NO_HOG=1`.
pub struct HogGuard {
    device_id: u32,
    acquired: bool,
    pub status: HogStatus,
}

impl HogGuard {
    pub fn acquire(device_id: u32, request_exclusive: bool) -> Self {
        if !request_exclusive || std::env::var("ORBIS_NO_HOG").ok().as_deref() == Some("1") {
            return Self { device_id, acquired: false, status: HogStatus::DebugBypassed };
        }
        if device_id == 0 {
            return Self { device_id, acquired: false, status: HogStatus::Failed(-1) };
        }
        #[cfg(target_os = "macos")]
        {
            use crate::devices::ffi::*;
            let a = addr(K_AUDIO_DEVICE_PROP_HOG_MODE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
            let my_pid = std::process::id() as i32;
            if let Some(owner) = read_hog_pid(device_id, &a) {
                if owner == my_pid {
                    // Still ours (e.g. an earlier release failed): report it as held so the rate lock and Direct HAL run.
                    return Self { device_id, acquired: true, status: HogStatus::Acquired };
                }
                if owner != -1 {
                    return Self { device_id, acquired: false, status: HogStatus::Failed(-1) };
                }
            }
            // CoreAudio mutates `*inData` in place with the resulting owner `pid_t`.
            let mut pid = my_pid;
            // SAFETY: `pid` is a live, mutable i32 slot of the size passed; CoreAudio may write the owner back into it.
            let st = unsafe {
                AudioObjectSetPropertyData(device_id, &a, 0, std::ptr::null(), std::mem::size_of::<i32>() as u32, std::ptr::addr_of_mut!(pid).cast())
            };
            if st == 0 && pid == my_pid {
                Self { device_id, acquired: true, status: HogStatus::Acquired }
            } else {
                Self { device_id, acquired: false, status: HogStatus::Failed(if st == 0 { -1 } else { st }) }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self { device_id, acquired: false, status: HogStatus::Failed(-1) }
        }
    }

    pub fn is_exclusive(&self) -> bool {
        self.acquired
    }
}

impl Drop for HogGuard {
    fn drop(&mut self) {
        if !self.acquired {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            use crate::devices::ffi::*;
            let a = addr(K_AUDIO_DEVICE_PROP_HOG_MODE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
            let my_pid = std::process::id() as i32;
            if read_hog_pid(self.device_id, &a) != Some(my_pid) {
                return;
            }
            // Mutable stack slot: CoreAudio writes the updated owner `pid_t` back into `inData`.
            let mut release_pid: i32 = -1;
            // SAFETY: `release_pid` is a live, mutable i32 slot of the size passed.
            let _ = unsafe {
                AudioObjectSetPropertyData(
                    self.device_id,
                    &a,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<i32>() as u32,
                    std::ptr::addr_of_mut!(release_pid).cast(),
                )
            };
        }
    }
}

#[cfg(target_os = "macos")]
fn read_hog_pid(device_id: u32, prop: &crate::devices::ffi::AudioObjectPropertyAddress) -> Option<i32> {
    use crate::devices::ffi::AudioObjectGetPropertyData;
    let mut owner: i32 = -1;
    let mut sz = std::mem::size_of::<i32>() as u32;
    // SAFETY: `owner` is a live i32 and `sz` its size.
    let st = unsafe { AudioObjectGetPropertyData(device_id, prop, 0, std::ptr::null(), &mut sz, std::ptr::addr_of_mut!(owner).cast()) };
    (st == 0).then_some(owner)
}

/// Longest wait for a rate change: slow USB DACs relock for 2 s or more, and a decoder opened before they settle plays at the wrong speed.
pub const RATE_LOCK_MAX_MS: u64 = 5_000;

/// Requests CoreAudio nominal sample rate lock and waits up to `timeout_ms` (the wait ends as soon as the rate holds)
/// before falling back cleanly to `SystemResampled`.
pub fn lock_nominal_sample_rate(device_id: u32, target_rate: u32, supported_rates: &[u32], timeout_ms: u64) -> RateLockOutcome {
    if !supported_rates.contains(&target_rate) {
        let actual = supported_rates.first().copied().unwrap_or(48_000);
        return RateLockOutcome::FallbackShared { requested: target_rate, actual, reason: "requested rate unsupported by device".into() };
    }
    #[cfg(target_os = "macos")]
    {
        use crate::devices::ffi::*;
        if read_nominal_rate(device_id) == Some(target_rate) {
            try_enable_integer_format(device_id, target_rate);
            return RateLockOutcome::LockedNative(target_rate);
        }
        let a = addr(K_AUDIO_DEVICE_PROP_NOMINAL_RATE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let rate_f64 = f64::from(target_rate);
        // SAFETY: `rate_f64` is a live f64 and the size passed is its size.
        let st = unsafe { AudioObjectSetPropertyData(device_id, &a, 0, std::ptr::null(), std::mem::size_of::<f64>() as u32, (&rate_f64 as *const f64).cast()) };
        if st != 0 {
            return RateLockOutcome::FallbackShared {
                requested: target_rate,
                actual: read_nominal_rate(device_id).unwrap_or(0),
                reason: format!("CoreAudio rejected rate change (OSStatus {st})"),
            };
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(10, RATE_LOCK_MAX_MS));
        while Instant::now() < deadline {
            if read_nominal_rate(device_id) == Some(target_rate) {
                try_enable_integer_format(device_id, target_rate);
                return RateLockOutcome::LockedNative(target_rate);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // The rate the device holds now, read once more: a DAC that settled just after the last poll is locked, not "timed out".
        let actual = read_nominal_rate(device_id).unwrap_or(0);
        if actual == target_rate {
            try_enable_integer_format(device_id, target_rate);
            return RateLockOutcome::LockedNative(target_rate);
        }
        RateLockOutcome::FallbackShared { requested: target_rate, actual, reason: format!("CoreAudio rate lock timed out after {timeout_ms}ms") }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (device_id, timeout_ms);
        RateLockOutcome::FallbackShared { requested: target_rate, actual: 48_000, reason: "non-macOS platform".into() }
    }
}

/// Switches CoreAudio physical stream format to highest-bit-depth non-mixable Integer PCM at `target_rate` if supported.
#[cfg(target_os = "macos")]
fn try_enable_integer_format(device_id: u32, target_rate: u32) {
    use crate::devices::ffi::*;
    let avail_addr = addr(K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
    let phys_addr = addr(K_AUDIO_STREAM_PROP_PHYS_FORMAT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
    let target_f = f64::from(target_rate);
    for sid in output_streams(device_id) {
        let Some(descs) = read_prop_vec::<AudioStreamRangedDescription>(sid, &avail_addr) else {
            continue;
        };
        let best = descs
            .into_iter()
            .filter(|d| is_supported_integer_asbd(&d.format) && target_f >= d.rate_range.min - 1.0 && target_f <= d.rate_range.max + 1.0)
            .max_by_key(|d| d.format.bits_per_channel);
        if let Some(mut chosen) = best {
            chosen.format.sample_rate = target_f;
            // SAFETY: `chosen.format` is a live ASBD and the size passed is its size; CoreAudio only reads it.
            let _ = unsafe {
                AudioObjectSetPropertyData(
                    sid,
                    &phys_addr,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<AudioStreamBasicDescription>() as u32,
                    (&chosen.format as *const AudioStreamBasicDescription).cast(),
                )
            };
            break;
        }
    }
}
