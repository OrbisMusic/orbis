// Calls AudioUnitRender and serves the plugin's input callback.
#![allow(unsafe_code)]

use super::AU_MAX_FRAMES;
use super::ffi::{
    Asbd, AudioBuffer, AudioTimeStamp, AudioUnitInitialize, AudioUnitRender, AudioUnitReset, AudioUnitSetProperty, AudioUnitUninitialize, F32_NONINTERLEAVED,
    LPCM, OSStatus, PROP_MAX_FRAMES, PROP_RENDER_CALLBACK, PROP_STREAM_FORMAT, RenderCallback, SCOPE_GLOBAL, SCOPE_INPUT, SCOPE_OUTPUT, StereoBufferList,
};
use super::instance::AuInstance;
use crate::{Error, Result};
use std::ffi::c_void;
use std::sync::Arc;

/// Worker-side render state for one instance. Owns the input buffers the render callback reads.
pub struct AuRender {
    pub inst: Arc<AuInstance>,
    io: Box<RenderIo>,
    rate: u32,
    sample_time: f64,
}

struct RenderIo {
    input: [Vec<f32>; 2],
    frames: usize,
}

extern "C" fn render_input(
    ref_con: *mut c_void,
    _flags: *mut u32,
    _ts: *const AudioTimeStamp,
    _bus: u32,
    frames: u32,
    data: *mut StereoBufferList,
) -> OSStatus {
    if ref_con.is_null() || data.is_null() {
        return -50;
    }
    // SAFETY: `ref_con` is the worker-owned `RenderIo` set in `configure`; the AU calls this
    // synchronously from inside `AudioUnitRender` on that same worker thread.
    let (io, list) = unsafe { (&mut *ref_con.cast::<RenderIo>(), &mut *data) };
    let n = (frames as usize).min(io.frames);
    let ch_count = (list.count as usize).min(2);
    for (ch, buf) in list.buffers.iter_mut().take(ch_count).enumerate() {
        if buf.data.is_null() {
            buf.data = io.input[ch].as_mut_ptr().cast();
            buf.bytes = (n * 4) as u32;
        } else {
            let cap = (buf.bytes as usize / std::mem::size_of::<f32>()).min(n);
            // SAFETY: `buf.data` has at least `cap` writable `f32` samples per `buf.bytes`.
            unsafe { std::ptr::copy_nonoverlapping(io.input[ch].as_ptr(), buf.data.cast::<f32>(), cap) };
            buf.bytes = (cap * 4) as u32;
        }
    }
    0
}

impl AuRender {
    pub fn new(inst: Arc<AuInstance>) -> Self {
        Self { inst, io: Box::new(RenderIo { input: [vec![0.0; AU_MAX_FRAMES], vec![0.0; AU_MAX_FRAMES]], frames: 0 }), rate: 0, sample_time: 0.0 }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// (Re)initialises the plugin for stereo f32 at `rate`. Errors name the failing step.
    pub fn configure(&mut self, rate: u32) -> Result<()> {
        self.rate = 0;
        let u = self.inst.unit;
        let asbd = Asbd {
            rate: f64::from(rate),
            format: LPCM,
            flags: F32_NONINTERLEAVED,
            bytes_per_packet: 4,
            frames_per_packet: 1,
            bytes_per_frame: 4,
            channels: 2,
            bits: 32,
            reserved: 0,
        };
        let max = AU_MAX_FRAMES as u32;
        let cb = RenderCallback { proc_: render_input, ref_con: (&raw mut *self.io).cast() };
        // SAFETY: every property payload points at a correctly sized local that outlives the call.
        unsafe {
            let _ = AudioUnitUninitialize(u);
            let _ = AudioUnitSetProperty(u, PROP_MAX_FRAMES, SCOPE_GLOBAL, 0, (&raw const max).cast(), 4);
            for scope in [SCOPE_INPUT, SCOPE_OUTPUT] {
                let st = AudioUnitSetProperty(u, PROP_STREAM_FORMAT, scope, 0, (&raw const asbd).cast(), size_of::<Asbd>() as u32);
                if st != 0 {
                    return Err(Error::StereoFloatRejected(st));
                }
            }
            let st = AudioUnitSetProperty(u, PROP_RENDER_CALLBACK, SCOPE_INPUT, 0, (&raw const cb).cast(), size_of::<RenderCallback>() as u32);
            if st != 0 {
                return Err(Error::InputRefused(st));
            }
            let st = AudioUnitInitialize(u);
            if st != 0 {
                return Err(Error::InitFailed(st));
            }
        }
        self.rate = rate;
        self.sample_time = 0.0;
        Ok(())
    }

    /// Processes one block in place (`l.len() == r.len() <= AU_MAX_FRAMES`). On a render error
    /// the input passes through unchanged and `false` is returned.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32]) -> bool {
        let n = l.len().min(r.len()).min(AU_MAX_FRAMES);
        if n == 0 || self.rate == 0 {
            return true;
        }
        self.io.input[0][..n].copy_from_slice(&l[..n]);
        self.io.input[1][..n].copy_from_slice(&r[..n]);
        self.io.frames = n;
        let bytes = (n * 4) as u32;
        let mut list = StereoBufferList {
            count: 2,
            buffers: [AudioBuffer { channels: 1, bytes, data: l.as_mut_ptr().cast() }, AudioBuffer { channels: 1, bytes, data: r.as_mut_ptr().cast() }],
        };
        let ts = AudioTimeStamp { sample_time: self.sample_time, flags: 1, ..Default::default() };
        let mut flags = 0_u32;
        // SAFETY: the buffer list points at `n` writable samples per channel; the callback reads `io`.
        let st = unsafe { AudioUnitRender(self.inst.unit, &mut flags, &ts, 0, n as u32, &mut list) };
        self.sample_time += n as f64;
        if st != 0 {
            l[..n].copy_from_slice(&self.io.input[0][..n]);
            r[..n].copy_from_slice(&self.io.input[1][..n]);
            return false;
        }
        let ch_count = (list.count as usize).min(2);
        // A plugin may hand back its own buffers instead of filling ours.
        for (buf, dst) in list.buffers.iter().take(ch_count).zip([l, r]) {
            if !buf.data.is_null() && buf.data.cast::<f32>() != dst.as_mut_ptr() {
                let avail = (buf.bytes as usize / std::mem::size_of::<f32>()).min(n);
                // SAFETY: the AU returned `avail` valid samples in its own buffer.
                unsafe { std::ptr::copy_nonoverlapping(buf.data.cast::<f32>(), dst.as_mut_ptr(), avail) };
                dst[avail..n].fill(0.0);
            }
        }
        true
    }

    /// Clears tails and internal history (seek / new track).
    pub fn reset(&mut self) {
        // SAFETY: plain reset on a live instance.
        unsafe {
            let _ = AudioUnitReset(self.inst.unit, SCOPE_GLOBAL, 0);
        }
        self.sample_time = 0.0;
    }
}

impl Drop for AuRender {
    fn drop(&mut self) {
        #[repr(C)]
        struct NullCallback {
            proc_: *const c_void,
            ref_con: *const c_void,
        }
        let null_cb = NullCallback { proc_: std::ptr::null(), ref_con: std::ptr::null() };
        // SAFETY: clears the render callback while `self.io` is still alive, and uninitializes only if configured.
        unsafe {
            let _ = AudioUnitSetProperty(
                self.inst.unit,
                PROP_RENDER_CALLBACK,
                SCOPE_INPUT,
                0,
                (&raw const null_cb).cast(),
                std::mem::size_of::<NullCallback>() as u32,
            );
            if self.rate != 0 {
                let _ = AudioUnitUninitialize(self.inst.unit);
            }
        }
    }
}
