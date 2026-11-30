use crate::convolution::{Complex64, fft_radix2};
use orbis_types::MeterTapSnapshot;
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

const FFT_N: usize = 512;
/// Recent output kept for the visualizer: 8192 stereo frames (~170ms at 48kHz).
const PCM_FRAMES: usize = 8192;

/// Lock-free, allocation-free audio meter & 64-bin spectrum tap read by 120Hz GPUI shaders and Remote WS.
pub struct MeterTap {
    rms_l: AtomicU32,
    rms_r: AtomicU32,
    peak_l: AtomicU32,
    peak_r: AtomicU32,
    peak_lin_l: AtomicU32,
    peak_lin_r: AtomicU32,
    bins: [AtomicU8; 64],
    pcm: Box<[AtomicU32]>,
    pcm_written: AtomicU64,
    /// Only the visualizer reads `pcm`; while it is closed the audio thread skips the copy.
    pcm_on: AtomicU32,
}

impl Default for MeterTap {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterTap {
    pub fn new() -> Self {
        Self {
            rms_l: AtomicU32::new((-96.0_f32).to_bits()),
            rms_r: AtomicU32::new((-96.0_f32).to_bits()),
            peak_l: AtomicU32::new((-96.0_f32).to_bits()),
            peak_r: AtomicU32::new((-96.0_f32).to_bits()),
            peak_lin_l: AtomicU32::new(0.0_f32.to_bits()),
            peak_lin_r: AtomicU32::new(0.0_f32.to_bits()),
            bins: std::array::from_fn(|_| AtomicU8::new(0)),
            pcm: (0..PCM_FRAMES * 2).map(|_| AtomicU32::new(0)).collect(),
            pcm_written: AtomicU64::new(0),
            pcm_on: AtomicU32::new(0),
        }
    }

    pub fn snapshot(&self) -> MeterTapSnapshot {
        MeterTapSnapshot {
            rms_db: [
                f32::from_bits(self.rms_l.load(Ordering::Relaxed)),
                f32::from_bits(self.rms_r.load(Ordering::Relaxed)),
            ],
            peak_db: [
                f32::from_bits(self.peak_l.load(Ordering::Relaxed)),
                f32::from_bits(self.peak_r.load(Ordering::Relaxed)),
            ],
            peak_linear: [
                f32::from_bits(self.peak_lin_l.load(Ordering::Relaxed)),
                f32::from_bits(self.peak_lin_r.load(Ordering::Relaxed)),
            ],
            spectrum_64: self.bins.iter().map(|b| b.load(Ordering::Relaxed)).collect(),
        }
    }

    /// Counted, so overlapping visualizer stages (close + reopen in one frame) keep capture on until the last goes.
    pub fn set_pcm_capture(&self, on: bool) {
        if on {
            self.pcm_on.fetch_add(1, Ordering::Relaxed);
        } else {
            let _ = self.pcm_on.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
        }
    }

    /// Appends the stereo frames written since `*cursor` to `out` (newest `PCM_FRAMES` at most) and advances it.
    /// shortcut: a frame being overwritten mid-copy can tear; harmless for a visualizer, not for audio.
    pub fn read_pcm_since(&self, cursor: &mut u64, out: &mut Vec<f32>) {
        let written = self.pcm_written.load(Ordering::Acquire);
        let start = (*cursor).max(written.saturating_sub(PCM_FRAMES as u64));
        for f in start..written {
            let i = (f as usize % PCM_FRAMES) * 2;
            out.push(f32::from_bits(self.pcm[i].load(Ordering::Relaxed)));
            out.push(f32::from_bits(self.pcm[i + 1].load(Ordering::Relaxed)));
        }
        *cursor = written;
    }

    pub fn clear(&self) {
        let floor = (-96.0_f32).to_bits();
        self.rms_l.store(floor, Ordering::Relaxed);
        self.rms_r.store(floor, Ordering::Relaxed);
        self.peak_l.store(floor, Ordering::Relaxed);
        self.peak_r.store(floor, Ordering::Relaxed);
        self.peak_lin_l.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.peak_lin_r.store(0.0_f32.to_bits(), Ordering::Relaxed);
        for b in &self.bins {
            b.store(0, Ordering::Relaxed);
        }
    }
}

/// Pre-allocated audio-thread meter writer (zero heap allocations inside `ingest`).
pub struct MeterWriter {
    tap: Arc<MeterTap>,
    hann: [f64; FFT_N],
    ring: [f64; FFT_N],
    ring_pos: usize,
    pcm_pos: u64,
    work: [Complex64; FFT_N],
    bin_ranges: [(usize, usize); 64],
}

impl MeterWriter {
    pub fn new(tap: Arc<MeterTap>) -> Self {
        let mut hann = [0.0_f64; FFT_N];
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * i as f64 / (FFT_N - 1) as f64).cos());
        }
        let max_bin = FFT_N / 2 - 1;
        let mut bin_ranges = [(1_usize, 2_usize); 64];
        for (i, slot) in bin_ranges.iter_mut().enumerate() {
            let t0 = i as f64 / 64.0;
            let t1 = (i + 1) as f64 / 64.0;
            let b0 = (1.0 * (max_bin as f64).powf(t0)).floor() as usize;
            let b1 = ((1.0 * (max_bin as f64).powf(t1)).ceil() as usize).max(b0 + 1).min(max_bin);
            *slot = (b0.max(1), b1.max(b0.max(1) + 1).min(max_bin + 1));
        }
        Self {
            tap,
            hann,
            ring: [0.0; FFT_N],
            ring_pos: 0,
            pcm_pos: 0,
            work: [Complex64::default(); FFT_N],
            bin_ranges,
        }
    }

    pub fn tap(&self) -> Arc<MeterTap> {
        Arc::clone(&self.tap)
    }

    pub fn ingest_stereo_f32(&mut self, interleaved: &[f32]) {
        let mut sq_l = 0.0_f64;
        let mut sq_r = 0.0_f64;
        let mut pk_l = 0.0_f32;
        let mut pk_r = 0.0_f32;
        let mut frames = 0_usize;
        let pcm_on = self.tap.pcm_on.load(Ordering::Relaxed) > 0;
        for pair in interleaved.as_chunks::<2>().0 {
            let (l, r) = (pair[0], pair[1]);
            sq_l += f64::from(l) * f64::from(l);
            sq_r += f64::from(r) * f64::from(r);
            pk_l = pk_l.max(l.abs());
            pk_r = pk_r.max(r.abs());
            frames += 1;
            if pcm_on {
                let slot = ((self.pcm_pos as usize) % PCM_FRAMES) * 2;
                self.tap.pcm[slot].store(l.to_bits(), Ordering::Relaxed);
                self.tap.pcm[slot + 1].store(r.to_bits(), Ordering::Relaxed);
                self.pcm_pos += 1;
            }
            self.ring[self.ring_pos] = 0.5 * (f64::from(l) + f64::from(r));
            self.ring_pos += 1;
            if self.ring_pos >= FFT_N {
                self.ring_pos = 0;
                self.compute_spectrum();
            }
        }
        if frames == 0 {
            return;
        }
        self.tap.pcm_written.store(self.pcm_pos, Ordering::Release);
        let rms_l = (sq_l / frames as f64).sqrt() as f32;
        let rms_r = (sq_r / frames as f64).sqrt() as f32;
        self.tap.rms_l.store(lin_to_db(rms_l).to_bits(), Ordering::Relaxed);
        self.tap.rms_r.store(lin_to_db(rms_r).to_bits(), Ordering::Relaxed);
        self.tap.peak_l.store(lin_to_db(pk_l).to_bits(), Ordering::Relaxed);
        self.tap.peak_r.store(lin_to_db(pk_r).to_bits(), Ordering::Relaxed);
        self.tap.peak_lin_l.store(pk_l.to_bits(), Ordering::Relaxed);
        self.tap.peak_lin_r.store(pk_r.to_bits(), Ordering::Relaxed);
    }

    fn compute_spectrum(&mut self) {
        for i in 0..FFT_N {
            self.work[i] = Complex64::new(self.ring[i] * self.hann[i], 0.0);
        }
        fft_radix2(&mut self.work, false);
        let scale = 2.0 / FFT_N as f64;
        for (idx, &(b0, b1)) in self.bin_ranges.iter().enumerate() {
            let mut max_mag = 0.0_f64;
            for c in &self.work[b0..b1] {
                max_mag = max_mag.max((c.re * c.re + c.im * c.im).sqrt() * scale);
            }
            let db = (20.0 * max_mag.max(1e-5).log10()).clamp(-80.0, 0.0);
            let norm = (((db + 80.0) / 80.0) * 255.0).round().clamp(0.0, 255.0) as u8;
            self.tap.bins[idx].store(norm, Ordering::Relaxed);
        }
    }
}

#[inline]
fn lin_to_db(v: f32) -> f32 {
    if v <= 1e-5 { -96.0 } else { (20.0 * v.log10()).clamp(-96.0, 6.0) }
}

#[cfg(test)]
mod pcm_tests {
    use super::*;

    #[test]
    fn read_pcm_since_returns_only_new_frames_and_caps_overruns() {
        let tap = Arc::new(MeterTap::new());
        let mut w = MeterWriter::new(Arc::clone(&tap));
        let (mut cur, mut out) = (0, Vec::new());
        w.ingest_stereo_f32(&[9.0, 9.0]);
        tap.read_pcm_since(&mut cur, &mut out);
        assert!(out.is_empty(), "capture is off until the visualizer asks");
        tap.set_pcm_capture(true);
        w.ingest_stereo_f32(&[0.1, 0.2, 0.3, 0.4]);
        tap.read_pcm_since(&mut cur, &mut out);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4]);
        out.clear();
        tap.read_pcm_since(&mut cur, &mut out);
        assert!(out.is_empty());
        w.ingest_stereo_f32(&vec![0.5; (PCM_FRAMES + 10) * 2]);
        tap.read_pcm_since(&mut cur, &mut out);
        assert_eq!(out.len(), PCM_FRAMES * 2);
        tap.set_pcm_capture(true);
        tap.set_pcm_capture(false);
        out.clear();
        w.ingest_stereo_f32(&[0.7, 0.7]);
        tap.read_pcm_since(&mut cur, &mut out);
        assert_eq!(out, [0.7, 0.7], "one stage still open keeps capture on");
    }
}
