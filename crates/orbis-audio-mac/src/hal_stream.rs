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

    #[inline]
    unsafe fn write_i32_at(base: *mut u8, idx: usize, val: i32) {
        unsafe { std::ptr::write_unaligned(base.add(idx * 4).cast::<i32>(), val); }
    }

    #[inline]
    unsafe fn write_f32_at(base: *mut u8, idx: usize, val: f32) {
        unsafe { std::ptr::write_unaligned(base.add(idx * 4).cast::<f32>(), val); }
    }

    /// Real-time CoreAudio IOProc: zero heap allocations, zero locks, handles planar & unaligned buffers safely.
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
        let num_buffers = unsafe { (*out_data).num_buffers } as usize;
        if num_buffers == 0 {
            return 0;
        }
        // SAFETY: CoreAudio `AudioBufferList` is a flexible-array struct with `num_buffers` entries.
        let buffers = unsafe {
            std::slice::from_raw_parts_mut(
                std::ptr::addr_of_mut!((*out_data).buffers).cast::<AudioBuffer>(),
                num_buffers,
            )
        };
        let want_gen = ctx.active_gen.load(Ordering::Acquire);
        while let Ok((g, _)) = ctx.consumer.peek() {
            if *g != want_gen { let _ = ctx.consumer.pop(); } else { break; }
        }
        let playing = ctx.playing.load(Ordering::Relaxed);

        if num_buffers >= 2 {
            fill_planar(ctx, buffers, want_gen, playing);
            return 0;
        }
        let buf = &mut buffers[0];
        if buf.data.is_null() || buf.data_byte_size == 0 {
            return 0;
        }
        let ch = ctx.channels.max(1);
        let byte_len = buf.data_byte_size as usize;
        let base = buf.data.cast::<u8>();

        match ctx.fmt_kind {
            HalFormatKind::Int32 => {
                let frames = (byte_len / 4) / ch;
                for f in 0..frames {
                    let pair = next_word(ctx, want_gen, playing);
                    let off = f * ch;
                    unsafe {
                        write_i32_at(base, off, pair[0]);
                        if ch > 1 { write_i32_at(base, off + 1, pair[1]); }
                        for c in 2..ch { write_i32_at(base, off + c, 0); }
                    }
                }
            }
            HalFormatKind::Int24Packed => {
                let frame_bytes = ch * 3;
                let bytes = unsafe { std::slice::from_raw_parts_mut(base, byte_len) };
                for frame in bytes.chunks_exact_mut(frame_bytes) {
                    let pair = next_word(ctx, want_gen, playing);
                    write_i24_le(&mut frame[0..3], pair[0]);
                    if ch > 1 { write_i24_le(&mut frame[3..6], pair[1]); }
                    for b in frame.iter_mut().skip(6) { *b = 0; }
                }
            }
            HalFormatKind::Float32 => {
                const INV: f32 = 1.0 / 2_147_483_648.0;
                let frames = (byte_len / 4) / ch;
                for f in 0..frames {
                    let pair = next_word(ctx, want_gen, playing);
                    let off = f * ch;
                    unsafe {
                        write_f32_at(base, off, pair[0] as f32 * INV);
                        if ch > 1 { write_f32_at(base, off + 1, pair[1] as f32 * INV); }
                        for c in 2..ch { write_f32_at(base, off + c, 0.0); }
                    }
                }
            }
        }
        0
    }

    fn fill_planar(ctx: &mut IoProcContext, buffers: &mut [AudioBuffer], want_gen: u32, playing: bool) {
        const INV: f32 = 1.0 / 2_147_483_648.0;
        let b0 = &buffers[0];
        let b1 = &buffers[1];
        if b0.data.is_null() || b1.data.is_null() {
            return;
        }
        let min_bytes = (b0.data_byte_size as usize).min(b1.data_byte_size as usize);
        match ctx.fmt_kind {
            HalFormatKind::Int32 => {
                let frames = min_bytes / 4;
                for f in 0..frames {
                    let pair = next_word(ctx, want_gen, playing);
                    unsafe {
                        write_i32_at(b0.data.cast::<u8>(), f, pair[0]);
                        write_i32_at(b1.data.cast::<u8>(), f, pair[1]);
                    }
                }
            }
            HalFormatKind::Float32 => {
                let frames = min_bytes / 4;
                for f in 0..frames {
                    let pair = next_word(ctx, want_gen, playing);
                    unsafe {
                        write_f32_at(b0.data.cast::<u8>(), f, pair[0] as f32 * INV);
                        write_f32_at(b1.data.cast::<u8>(), f, pair[1] as f32 * INV);
                    }
                }
            }
            HalFormatKind::Int24Packed => {
                let frames = min_bytes / 3;
                let s0 = unsafe { std::slice::from_raw_parts_mut(b0.data.cast::<u8>(), frames * 3) };
                let s1 = unsafe { std::slice::from_raw_parts_mut(b1.data.cast::<u8>(), frames * 3) };
                for f in 0..frames {
                    let pair = next_word(ctx, want_gen, playing);
                    write_i24_le(&mut s0[f * 3..f * 3 + 3], pair[0]);
                    write_i24_le(&mut s1[f * 3..f * 3 + 3], pair[1]);
                }
            }
        }
        for extra in buffers.iter_mut().skip(2) {
            if !extra.data.is_null() && extra.data_byte_size > 0 {
                unsafe { std::ptr::write_bytes(extra.data.cast::<u8>(), 0, extra.data_byte_size as usize); }
            }
        }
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

    /// Reads the stream's **VirtualFormat** (`'sfmt'`), which defines the exact IOProc buffer format.
    fn detect_stream_format(device_id: AudioObjectID) -> Option<(HalFormatKind, usize)> {
        let streams = output_streams(device_id);
        let sid = *streams.first()?;
        let a = addr(K_AUDIO_STREAM_PROP_VIRTUAL_FORMAT, K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL);
        let mut asbd = AudioStreamBasicDescription::default();
        let mut sz = std::mem::size_of::<AudioStreamBasicDescription>() as u32;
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
        destroy_status == 0
            || destroy_status == K_AUDIO_HARDWARE_BAD_OBJECT_ERROR
            || destroy_status == K_AUDIO_HARDWARE_BAD_DEVICE_ERROR
    }

    pub struct HalOutputStream {
        device_id: AudioObjectID,
        proc_id: AudioDeviceIOProcID,
        ctx_ptr: *mut IoProcContext,
        pub format_kind: HalFormatKind,
    }

    impl HalOutputStream {
        /// Opens a direct CoreAudio IOProc stream. For `dop_mode`, rejects float virtual formats for tweeter safety.
        pub fn open(
            device_id: AudioObjectID,
            consumer: Consumer<HalWordFrame>,
            active_gen: Arc<AtomicU32>,
            playing: Arc<AtomicBool>,
            dop_mode: bool,
        ) -> Result<Self, String> {
            let (fmt_kind, channels) = detect_stream_format(device_id)
                .ok_or_else(|| "Unable to read supported CoreAudio virtual stream format".to_string())?;
            if dop_mode && fmt_kind == HalFormatKind::Float32 {
                return Err("DoP v1.1 requires integer CoreAudio virtual stream; refusing float output".into());
            }
            let ctx = Box::new(IoProcContext {
                consumer, active_gen, playing, dop_mode, odd_silence: false, fmt_kind, channels,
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
                    let dst = AudioDeviceDestroyIOProcID(device_id, proc_id);
                    if safe_to_free_ctx(dst) { drop(Box::from_raw(ctx_ptr)); }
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
pub struct HalOutputStream { pub format_kind: HalFormatKind }

#[cfg(not(target_os = "macos"))]
impl HalOutputStream {
    pub fn open(_: u32, _: Consumer<HalWordFrame>, _: Arc<AtomicU32>, _: Arc<AtomicBool>, _: bool) -> Result<Self, String> {
        Err("CoreAudio HAL stream is only available on macOS".into())
    }
}
