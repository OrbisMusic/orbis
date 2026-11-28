use super::RateLockOutcome;
use std::time::{Duration, Instant};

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
        let a = addr(
            K_AUDIO_DEVICE_PROP_NOMINAL_RATE,
            K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
        );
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
    let avail_addr = addr(
        K_AUDIO_STREAM_PROP_AVAIL_PHYS_FORMATS,
        K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
    );
    let phys_addr = addr(
        K_AUDIO_STREAM_PROP_PHYS_FORMAT,
        K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
    );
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
