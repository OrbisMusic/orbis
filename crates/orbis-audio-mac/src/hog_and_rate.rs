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
            let pid = std::process::id() as i32;
            let st = unsafe {
                AudioObjectSetPropertyData(
                    device_id,
                    &a,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<i32>() as u32,
                    (&pid as *const i32).cast(),
                )
            };
            if st == 0 {
                Self { device_id, acquired: true, status: HogStatus::Acquired }
            } else {
                Self { device_id, acquired: false, status: HogStatus::Failed(st) }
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
            let release_pid: i32 = -1;
            let _ = unsafe {
                AudioObjectSetPropertyData(
                    self.device_id,
                    &a,
                    0,
                    std::ptr::null(),
                    std::mem::size_of::<i32>() as u32,
                    (&release_pid as *const i32).cast(),
                )
            };
        }
    }
}

/// Requests CoreAudio nominal sample rate lock and waits up to `timeout_ms` (`1500ms` default)
/// before falling back cleanly to `SystemResampled`.
pub fn lock_nominal_sample_rate(
    device_id: u32,
    target_rate: u32,
    supported_rates: &[u32],
    timeout_ms: u64,
) -> RateLockOutcome {
    if !supported_rates.contains(&target_rate) {
        let actual = supported_rates.first().copied().unwrap_or(48_000);
        return RateLockOutcome::FallbackShared {
            requested: target_rate,
            actual,
            reason: "requested rate unsupported by device".into(),
        };
    }
    #[cfg(target_os = "macos")]
    {
        use crate::devices::ffi::*;
        if read_nominal_rate(device_id) == target_rate {
            try_enable_integer_format(device_id, target_rate);
            return RateLockOutcome::LockedNative(target_rate);
        }
        let a = addr(K_AUDIO_DEVICE_PROP_NOMINAL_RATE, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let rate_f64 = f64::from(target_rate);
        let st = unsafe {
            AudioObjectSetPropertyData(
                device_id,
                &a,
                0,
                std::ptr::null(),
                std::mem::size_of::<f64>() as u32,
                (&rate_f64 as *const f64).cast(),
            )
        };
        if st != 0 {
            return RateLockOutcome::FallbackShared {
                requested: target_rate,
                actual: read_nominal_rate(device_id),
                reason: format!("CoreAudio rejected rate change (OSStatus {st})"),
            };
        }
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(10, 1_500));
        while Instant::now() < deadline {
            if read_nominal_rate(device_id) == target_rate {
                try_enable_integer_format(device_id, target_rate);
                return RateLockOutcome::LockedNative(target_rate);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        RateLockOutcome::FallbackShared {
            requested: target_rate,
            actual: read_nominal_rate(device_id),
            reason: format!("CoreAudio rate lock timed out after {timeout_ms}ms"),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (device_id, timeout_ms);
        RateLockOutcome::FallbackShared {
            requested: target_rate,
            actual: 48_000,
            reason: "non-macOS platform".into(),
        }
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
            .filter(|d| {
                let fl = d.format.format_flags;
                (fl & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0
                    && (fl & K_AUDIO_FORMAT_FLAG_IS_NON_MIXABLE) != 0
                    && target_f >= d.rate_range.min - 1.0
                    && target_f <= d.rate_range.max + 1.0
            })
            .max_by_key(|d| d.format.bits_per_channel);
        if let Some(mut chosen) = best {
            chosen.format.sample_rate = target_f;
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
