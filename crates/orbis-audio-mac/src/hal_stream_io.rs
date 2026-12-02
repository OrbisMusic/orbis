use super::HalFormatKind;
use crate::devices::ffi::*;
use orbis_dsp::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE};
use rtrb::Consumer;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub(super) struct IoProcContext {
    pub consumer: Consumer<super::HalWordFrame>,
    pub active_gen: Arc<AtomicU32>,
    pub playing: Arc<AtomicBool>,
    pub dop_mode: bool,
    /// Single DoP marker counter: every emitted word (real or silence) gets the next 0x05/0xFA marker here.
    pub odd_marker: bool,
    pub fmt_kind: HalFormatKind,
    pub channels: usize,
}

#[inline]
unsafe fn write_i32_at(base: *mut u8, idx: usize, val: i32) {
    unsafe {
        std::ptr::write_unaligned(base.add(idx * 4).cast::<i32>(), val);
    }
}

#[inline]
unsafe fn write_f32_at(base: *mut u8, idx: usize, val: f32) {
    unsafe {
        std::ptr::write_unaligned(base.add(idx * 4).cast::<f32>(), val);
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
    let mut pair = None;
    if playing {
        loop {
            match ctx.consumer.pop() {
                Ok((g, p)) if g == want_gen => {
                    pair = Some(p);
                    break;
                }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
    }
    if !ctx.dop_mode {
        return pair.unwrap_or([0, 0]);
    }
    const SILENCE: i32 = ((u32::from_be_bytes([0, 0, DSD_SILENCE_BYTE, DSD_SILENCE_BYTE])) << 8) as i32;
    let [l, r] = pair.unwrap_or([SILENCE, SILENCE]);
    // Re-stamp the marker so seeks, underruns and dropped words can never break the 0x05/0xFA cadence.
    let marker = i32::from_be_bytes([if ctx.odd_marker { DOP_MARKER_ODD } else { DOP_MARKER_EVEN }, 0, 0, 0]);
    ctx.odd_marker = !ctx.odd_marker;
    [(l & 0x00FF_FFFF) | marker, (r & 0x00FF_FFFF) | marker]
}

/// Real-time CoreAudio IOProc: zero heap allocations, zero locks, handles planar & unaligned buffers safely.
pub(super) unsafe extern "C" fn hal_io_proc(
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
    let buffers = unsafe { std::slice::from_raw_parts_mut(std::ptr::addr_of_mut!((*out_data).buffers).cast::<AudioBuffer>(), num_buffers) };
    let want_gen = ctx.active_gen.load(Ordering::Acquire);
    while let Ok((g, _)) = ctx.consumer.peek() {
        if *g != want_gen {
            let _ = ctx.consumer.pop();
        } else {
            break;
        }
    }
    let playing = ctx.playing.load(Ordering::Relaxed);
    if num_buffers >= 2 && buffers[0].num_channels < 2 {
        fill_planar(ctx, buffers, want_gen, playing);
        return 0;
    }
    fill_interleaved(ctx, &mut buffers[0], want_gen, playing);
    zero_buffers(&mut buffers[1..]);
    0
}

fn fill_interleaved(ctx: &mut IoProcContext, buf: &mut AudioBuffer, want_gen: u32, playing: bool) {
    if buf.data.is_null() || buf.data_byte_size == 0 {
        return;
    }
    let ch = ctx.channels.max(1);
    let byte_len = buf.data_byte_size as usize;
    let base = buf.data.cast::<u8>();
    match ctx.fmt_kind {
        HalFormatKind::Int32 => {
            for f in 0..(byte_len / 4) / ch {
                let (pair, off) = (next_word(ctx, want_gen, playing), f * ch);
                unsafe {
                    write_i32_at(base, off, pair[0]);
                    if ch > 1 {
                        write_i32_at(base, off + 1, pair[1]);
                    }
                    for c in 2..ch {
                        write_i32_at(base, off + c, 0);
                    }
                }
            }
        }
        HalFormatKind::Int24Packed => {
            let bytes = unsafe { std::slice::from_raw_parts_mut(base, byte_len) };
            for frame in bytes.chunks_exact_mut(ch * 3) {
                let pair = next_word(ctx, want_gen, playing);
                write_i24_le(&mut frame[0..3], pair[0]);
                if ch > 1 {
                    write_i24_le(&mut frame[3..6], pair[1]);
                }
                for b in frame.iter_mut().skip(6) {
                    *b = 0;
                }
            }
        }
        HalFormatKind::Float32 => {
            const INV: f32 = 1.0 / 2_147_483_648.0;
            for f in 0..(byte_len / 4) / ch {
                let (pair, off) = (next_word(ctx, want_gen, playing), f * ch);
                unsafe {
                    write_f32_at(base, off, pair[0] as f32 * INV);
                    if ch > 1 {
                        write_f32_at(base, off + 1, pair[1] as f32 * INV);
                    }
                    for c in 2..ch {
                        write_f32_at(base, off + c, 0.0);
                    }
                }
            }
        }
    }
}

fn fill_planar(ctx: &mut IoProcContext, buffers: &mut [AudioBuffer], want_gen: u32, playing: bool) {
    const INV: f32 = 1.0 / 2_147_483_648.0;
    let (b0, b1) = (&buffers[0], &buffers[1]);
    if b0.data.is_null() || b1.data.is_null() {
        return;
    }
    let min_bytes = (b0.data_byte_size as usize).min(b1.data_byte_size as usize);
    match ctx.fmt_kind {
        HalFormatKind::Int32 => {
            for f in 0..min_bytes / 4 {
                let pair = next_word(ctx, want_gen, playing);
                unsafe {
                    write_i32_at(b0.data.cast::<u8>(), f, pair[0]);
                    write_i32_at(b1.data.cast::<u8>(), f, pair[1]);
                }
            }
        }
        HalFormatKind::Float32 => {
            for f in 0..min_bytes / 4 {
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
    zero_buffers(&mut buffers[2..]);
}

fn zero_buffers(buffers: &mut [AudioBuffer]) {
    for extra in buffers {
        if !extra.data.is_null() && extra.data_byte_size > 0 {
            unsafe {
                std::ptr::write_bytes(extra.data.cast::<u8>(), 0, extra.data_byte_size as usize);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    #[test]
    fn dop_markers_alternate_across_odd_underruns_and_stale_packer_markers() {
        let (mut prod, consumer) = RingBuffer::<super::super::HalWordFrame>::new(16);
        let mut ctx = IoProcContext {
            consumer,
            active_gen: Arc::new(AtomicU32::new(1)),
            playing: Arc::new(AtomicBool::new(true)),
            dop_mode: true,
            odd_marker: false,
            fmt_kind: HalFormatKind::Int32,
            channels: 2,
        };
        // Packer-side markers are deliberately all EVEN (as after a seek reset); payload must survive.
        let w = (((u32::from(DOP_MARKER_EVEN) << 16) | 0x1234) << 8) as i32;
        let mut out = Vec::new();
        for _ in 0..3 {
            prod.push((1, [w, w])).unwrap();
        }
        for _ in 0..4 {
            out.push(next_word(&mut ctx, 1, true));
        } // 3 real + 1 underrun silence word
        prod.push((0, [w, w])).unwrap(); // stale generation, dropped
        for _ in 0..2 {
            prod.push((1, [w, w])).unwrap();
        }
        for _ in 0..2 {
            out.push(next_word(&mut ctx, 1, true));
        }
        for (i, [l, r]) in out.iter().enumerate() {
            let want = if i % 2 == 0 { DOP_MARKER_EVEN } else { DOP_MARKER_ODD };
            assert_eq!(((*l as u32) >> 24) as u8, want, "word {i}");
            assert_eq!(l, r);
        }
        assert_eq!((out[0][0] as u32 >> 8) & 0xFFFF, 0x1234);
        assert_eq!((out[3][0] as u32 >> 8) & 0xFFFF, 0x6969);
    }
}
