// Calls the CoreAudio HAL (IOProc create/start/stop/destroy) through FFI.
#![allow(unsafe_code)]

use crate::Result;
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};

/// One lock-free stereo frame for CoreAudio HAL Integer/DoP IOProc (`(generation, [L, R])`).
/// For `BitPerfectDoP`, words hold 24-bit DoP v1.1 values shifted into 32-bit MSB; the IOProc re-stamps the marker byte.
pub type HalWordFrame = (u32, [i32; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalFormatKind {
    Int32,
    Int24Packed,
    Float32,
}

/// Runs `start` up to four times with a short backoff; true once it succeeds. A device that just changed
/// rate or was released by another app can refuse its first start (seen on macOS 26) and accept the next.
pub fn retry_start(mut start: impl FnMut() -> bool) -> bool {
    [0_u64, 25, 75, 200].into_iter().any(|ms| {
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        start()
    })
}

#[cfg(target_os = "macos")]
#[path = "hal_stream_io.rs"]
mod hal_stream_io;

#[cfg(target_os = "macos")]
mod mac {
    use super::hal_stream_io::{IoProcContext, hal_io_proc};
    use super::*;
    use crate::Error;
    use crate::devices::ffi::*;

    /// Reads the stream's **VirtualFormat** (`'sfmt'`), which defines the exact IOProc buffer format.
    fn detect_stream_format(device_id: AudioObjectID) -> Option<(HalFormatKind, usize)> {
        let streams = output_streams(device_id);
        let sid = *streams.first()?;
        let a = addr(K_AUDIO_STREAM_PROP_VIRTUAL_FORMAT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut asbd = AudioStreamBasicDescription::default();
        let mut sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
        // SAFETY: `a` and `asbd` are live locals and `sz` is exactly the ASBD size CoreAudio may write.
        if unsafe { AudioObjectGetPropertyData(sid, &a, 0, std::ptr::null(), &mut sz, (&mut asbd as *mut AudioStreamBasicDescription).cast()) } != 0 {
            return None;
        }
        if asbd.format_id != K_AUDIO_FORMAT_LINEAR_PCM || (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_BIG_ENDIAN) != 0 {
            return None;
        }
        let ch = asbd.channels_per_frame.max(1) as usize;
        let non_interleaved = (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_NON_INTERLEAVED) != 0;
        let expected_ch = if non_interleaved { 1 } else { asbd.channels_per_frame.max(1) };
        let kind = if (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_FLOAT) != 0 && asbd.bits_per_channel == 32 && asbd.bytes_per_frame == expected_ch * 4 {
            HalFormatKind::Float32
        } else if (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0 && asbd.bits_per_channel == 24 && asbd.bytes_per_frame == expected_ch * 3 {
            HalFormatKind::Int24Packed
        } else if (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0 && asbd.bits_per_channel == 32 && asbd.bytes_per_frame == expected_ch * 4 {
            HalFormatKind::Int32
        } else {
            return None;
        };
        Some((kind, ch))
    }

    fn safe_to_free_ctx(destroy_status: OSStatus) -> bool {
        destroy_status == 0 || destroy_status == K_AUDIO_HARDWARE_BAD_OBJECT_ERROR || destroy_status == K_AUDIO_HARDWARE_BAD_DEVICE_ERROR
    }

    pub struct HalOutputStream {
        device_id: AudioObjectID,
        proc_id: AudioDeviceIOProcID,
        ctx_ptr: *mut IoProcContext,
    }

    impl HalOutputStream {
        /// Opens a direct CoreAudio IOProc stream. For `dop_mode`, rejects float virtual formats for tweeter safety.
        pub fn open(
            device_id: AudioObjectID,
            consumer: Consumer<HalWordFrame>,
            active_gen: Arc<AtomicU32>,
            playing: Arc<AtomicBool>,
            dop_mode: bool,
        ) -> Result<Self> {
            let (fmt_kind, channels) = detect_stream_format(device_id).ok_or(Error::StreamFormatUnreadable)?;
            if dop_mode && fmt_kind == HalFormatKind::Float32 {
                return Err(Error::DopNeedsIntegerStream);
            }
            let ctx =
                Box::new(IoProcContext { consumer, active_gen, playing, dop_mode, odd_marker: false, fmt_kind, channels, declick: crate::Declick::new() });
            let ctx_ptr = Box::into_raw(ctx);
            let mut proc_id: AudioDeviceIOProcID = std::ptr::null_mut();
            // SAFETY: `hal_io_proc` matches `AudioDeviceIOProc`; `ctx_ptr` is a live boxed `IoProcContext` that stays
            // allocated until the IOProc is destroyed; `proc_id` is a valid out-pointer.
            let st = unsafe { AudioDeviceCreateIOProcID(device_id, hal_io_proc, ctx_ptr.cast(), &mut proc_id) };
            if st != 0 || proc_id.is_null() {
                // SAFETY: no IOProc was registered, so nothing else can reach `ctx_ptr`; it came from `Box::into_raw`.
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(Error::CreateIoProc(st));
            }
            let mut st2 = 0;
            let started = retry_start(|| {
                // SAFETY: `proc_id` was just created for `device_id` and is not destroyed yet.
                st2 = unsafe { AudioDeviceStart(device_id, proc_id) };
                st2 == 0
            });
            if !started {
                // SAFETY: `proc_id` is live; `ctx_ptr` (from `Box::into_raw`) is freed only once CoreAudio reports the
                // IOProc destroyed or its device gone, so the HAL can never call back into freed memory.
                unsafe {
                    let dst = AudioDeviceDestroyIOProcID(device_id, proc_id);
                    if safe_to_free_ctx(dst) {
                        drop(Box::from_raw(ctx_ptr));
                    }
                }
                return Err(Error::StartRefused(st2));
            }
            Ok(Self { device_id, proc_id, ctx_ptr })
        }
    }

    impl Drop for HalOutputStream {
        fn drop(&mut self) {
            // SAFETY: `proc_id` belongs to `device_id` and is stopped/destroyed exactly once here; `ctx_ptr` (from
            // `Box::into_raw`) is freed only after the destroy succeeded or the device is gone, then nulled.
            unsafe {
                let _ = AudioDeviceStop(self.device_id, self.proc_id);
                let dst = AudioDeviceDestroyIOProcID(self.device_id, self.proc_id);
                if !self.ctx_ptr.is_null() && safe_to_free_ctx(dst) {
                    drop(Box::from_raw(self.ctx_ptr));
                    self.ctx_ptr = std::ptr::null_mut();
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::HalOutputStream;

#[cfg(not(target_os = "macos"))]
pub struct HalOutputStream;

#[cfg(not(target_os = "macos"))]
impl HalOutputStream {
    pub fn open(_: u32, _: Consumer<HalWordFrame>, _: Arc<AtomicU32>, _: Arc<AtomicBool>, _: bool) -> Result<Self> {
        Err(crate::Error::HalNeedsMacos)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn retry_start_stops_on_first_success_and_gives_up_after_four() {
        let mut calls = 0;
        assert!(super::retry_start(|| {
            calls += 1;
            calls == 2
        }));
        assert_eq!(calls, 2);
        calls = 0;
        assert!(!super::retry_start(|| {
            calls += 1;
            false
        }));
        assert_eq!(calls, 4);
    }
}
