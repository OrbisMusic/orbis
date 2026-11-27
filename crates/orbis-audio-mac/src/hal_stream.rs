use orbis_dsp::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// One lock-free stereo frame for CoreAudio HAL Integer/DoP IOProc (`(generation, [L, R])`).
/// For `BitPerfectDoP`, words hold raw 24-bit DoP v1.1 values (`0x05`/`0xFA` MSB) shifted into 32-bit MSB.
pub type HalWordFrame = (u32, [i32; 2]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalFormatKind {
    Int32,
    Int24Packed,
    Float32,
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::devices::ffi::*;
    use std::ffi::c_void;

    struct IoProcContext {
        consumer: Consumer<HalWordFrame>,
        active_gen: Arc<AtomicU32>,
        playing: Arc<AtomicBool>,
        dop_mode: bool,
        odd_silence: bool,
        fmt_kind: HalFormatKind,
        channels: usize,
    }

    /// Real-time CoreAudio IOProc: zero heap allocations, zero locks, zero syscalls.
    unsafe extern "C" fn hal_io_proc(
        _dev: AudioObjectID,
        _now: *const c_void,
        _in_data: *const AudioBufferList,
        _in_time: *const c_void,
        out_data: *mut AudioBufferList,
        _out_time: *const c_void,
        client: *mut c_void,
    ) -> OSStatus {
        if out_data.is_null() || client.is_null() {
            return 0;
        }
        let ctx = unsafe { &mut *(client as *mut IoProcContext) };
        let list = unsafe { &mut *out_data };
        if list.num_buffers == 0 {
            return 0;
        }
        let buf = &mut list.buffers[0];
        if buf.data.is_null() || buf.data_byte_size == 0 {
            return 0;
        }
        let want_gen = ctx.active_gen.load(Ordering::Acquire);
        while let Ok((g, _)) = ctx.consumer.peek() {
            if *g != want_gen {
                let _ = ctx.consumer.pop();
            } else {
                break;
            }
        }
        let playing = ctx.playing.load(Ordering::Relaxed);
        let ch = ctx.channels.max(1);

        match ctx.fmt_kind {
            HalFormatKind::Int32 => {
                let samples = buf.data_byte_size as usize / 4;
                let slice = unsafe { std::slice::from_raw_parts_mut(buf.data as *mut i32, samples) };
                for frame in slice.chunks_mut(ch) {
                    let pair = next_word(ctx, want_gen, playing);
                    if let Some(s0) = frame.get_mut(0) { *s0 = pair[0]; }
                    if let Some(s1) = frame.get_mut(1) { *s1 = pair[1]; }
                    for extra in frame.iter_mut().skip(2) { *extra = 0; }
                }
            }
            HalFormatKind::Int24Packed => {
                let frame_bytes = ch * 3;
                let bytes = unsafe { std::slice::from_raw_parts_mut(buf.data as *mut u8, buf.data_byte_size as usize) };
                for frame in bytes.chunks_exact_mut(frame_bytes) {
                    let pair = next_word(ctx, want_gen, playing);
                    write_i24_le(&mut frame[0..3], pair[0]);
                    if ch > 1 {
                        write_i24_le(&mut frame[3..6], pair[1]);
                    }
                    for b in frame.iter_mut().skip(6) { *b = 0; }
                }
            }
            HalFormatKind::Float32 => {
                let samples = buf.data_byte_size as usize / 4;
                let slice = unsafe { std::slice::from_raw_parts_mut(buf.data as *mut f32, samples) };
                const INV: f32 = 1.0 / 2_147_483_648.0;
                for frame in slice.chunks_mut(ch) {
                    let pair = next_word(ctx, want_gen, playing);
                    if let Some(s0) = frame.get_mut(0) { *s0 = pair[0] as f32 * INV; }
                    if let Some(s1) = frame.get_mut(1) { *s1 = pair[1] as f32 * INV; }
                    for extra in frame.iter_mut().skip(2) { *extra = 0.0; }
                }
            }
        }
        0
    }

    #[inline]
    fn write_i24_le(dst: &mut [u8], sample_msb32: i32) {
        let raw = (sample_msb32 as u32) >> 8;
        dst[0] = (raw & 0xFF) as u8;
        dst[1] = ((raw >> 8) & 0xFF) as u8;
        dst[2] = ((raw >> 16) & 0xFF) as u8;
    }

    #[inline]
    fn next_word(ctx: &mut IoProcContext, want_gen: u32, playing: bool) -> [i32; 2] {
        if playing {
            loop {
                match ctx.consumer.pop() {
                    Ok((g, pair)) if g == want_gen => return pair,
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
        }
        if ctx.dop_mode {
            let marker = if ctx.odd_silence { DOP_MARKER_ODD } else { DOP_MARKER_EVEN };
            ctx.odd_silence = !ctx.odd_silence;
            let w24 = (u32::from(marker) << 16) | (u32::from(DSD_SILENCE_BYTE) << 8) | u32::from(DSD_SILENCE_BYTE);
            let shifted = (w24 << 8) as i32;
            [shifted, shifted]
        } else {
            [0, 0]
        }
    }

    fn detect_stream_format(device_id: AudioObjectID) -> Option<(HalFormatKind, usize)> {
        let streams = output_streams(device_id);
        let sid = *streams.first()?;
        let a = addr(K_AUDIO_STREAM_PROP_PHYS_FORMAT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut asbd = AudioStreamBasicDescription::default();
        let mut sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
        if unsafe { AudioObjectGetPropertyData(sid, &a, 0, std::ptr::null(), &mut sz, (&mut asbd as *mut AudioStreamBasicDescription).cast()) } != 0 {
            return None;
        }
        let ch = asbd.channels_per_frame.max(1) as usize;
        let kind = if (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_FLOAT) != 0 {
            HalFormatKind::Float32
        } else if (asbd.format_flags & K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER) != 0 && asbd.bits_per_channel == 24 && asbd.bytes_per_frame == asbd.channels_per_frame * 3 {
            HalFormatKind::Int24Packed
        } else {
            HalFormatKind::Int32
        };
        Some((kind, ch))
    }

    pub struct HalOutputStream {
        device_id: AudioObjectID,
        proc_id: AudioDeviceIOProcID,
        ctx_ptr: *mut IoProcContext,
        pub format_kind: HalFormatKind,
    }

    impl HalOutputStream {
        /// Opens a direct CoreAudio IOProc stream. For `dop_mode`, rejects float formats to guarantee hardware tweeter safety.
        pub fn open(
            device_id: AudioObjectID,
            consumer: Consumer<HalWordFrame>,
            active_gen: Arc<AtomicU32>,
            playing: Arc<AtomicBool>,
            dop_mode: bool,
        ) -> Result<Self, String> {
            let (fmt_kind, channels) = detect_stream_format(device_id)
                .ok_or_else(|| "Unable to read CoreAudio physical stream format".to_string())?;
            if dop_mode && fmt_kind == HalFormatKind::Float32 {
                return Err("DoP v1.1 requires integer CoreAudio stream; refusing float output".into());
            }
            let ctx = Box::new(IoProcContext {
                consumer,
                active_gen,
                playing,
                dop_mode,
                odd_silence: false,
                fmt_kind,
                channels,
            });
            let ctx_ptr = Box::into_raw(ctx);
            let mut proc_id: AudioDeviceIOProcID = std::ptr::null_mut();
            let st = unsafe { AudioDeviceCreateIOProcID(device_id, hal_io_proc, ctx_ptr.cast(), &mut proc_id) };
            if st != 0 || proc_id.is_null() {
                unsafe { drop(Box::from_raw(ctx_ptr)); }
                return Err(format!("AudioDeviceCreateIOProcID failed: OSStatus {st}"));
            }
            let st2 = unsafe { AudioDeviceStart(device_id, proc_id) };
            if st2 != 0 {
                unsafe {
                    let _ = AudioDeviceDestroyIOProcID(device_id, proc_id);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("AudioDeviceStart failed: OSStatus {st2}"));
            }
            Ok(Self { device_id, proc_id, ctx_ptr, format_kind: fmt_kind })
        }
    }

    impl Drop for HalOutputStream {
        fn drop(&mut self) {
            unsafe {
                let _ = AudioDeviceStop(self.device_id, self.proc_id);
                let _ = AudioDeviceDestroyIOProcID(self.device_id, self.proc_id);
                if !self.ctx_ptr.is_null() {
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
pub struct HalOutputStream {
    pub format_kind: HalFormatKind,
}

#[cfg(not(target_os = "macos"))]
impl HalOutputStream {
    pub fn open(
        _device_id: u32,
        _consumer: Consumer<HalWordFrame>,
        _active_gen: Arc<AtomicU32>,
        _playing: Arc<AtomicBool>,
        _dop_mode: bool,
    ) -> Result<Self, String> {
        Err("CoreAudio HAL stream is only available on macOS".into())
    }
}
