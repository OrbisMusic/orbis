use std::f64::consts::PI;

/// DoP Open Standard v1.1 constants: alternating `0x05` / `0xFA` markers and `0x69` silence.
pub const DOP_MARKER_EVEN: u8 = 0x05;
pub const DOP_MARKER_ODD: u8 = 0xFA;
pub const DSD_SILENCE_BYTE: u8 = 0x69;

/// Packs 1-bit DSD bytes (2 bytes = 16 DSD bits per channel per PCM frame) into 24-bit-in-32-bit DoP v1.1 words.
#[derive(Debug, Clone, Default)]
pub struct DoPPacker {
    odd_frame: bool,
}

impl DoPPacker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.odd_frame = false;
    }

    #[inline]
    fn next_marker(&mut self) -> u8 {
        let m = if self.odd_frame { DOP_MARKER_ODD } else { DOP_MARKER_EVEN };
        self.odd_frame = !self.odd_frame;
        m
    }

    /// Packs one stereo pair of 16-bit DSD payloads into `[L, R]` 24-bit DoP words (stored in low 24 bits of `u32`).
    #[inline]
    pub fn pack_stereo_word(&mut self, left: [u8; 2], right: [u8; 2]) -> [u32; 2] {
        let marker = u32::from(self.next_marker()) << 16;
        let l = marker | (u32::from(left[0]) << 8) | u32::from(left[1]);
        let r = marker | (u32::from(right[0]) << 8) | u32::from(right[1]);
        [l, r]
    }

    /// Emits `frames` of hardware-safe DSD `0x69` zero-modulation silence frames for rate/drain transitions.
    pub fn emit_silence(&mut self, frames: usize, out: &mut Vec<[u32; 2]>) {
        out.reserve(frames);
        for _ in 0..frames {
            out.push(self.pack_stereo_word([DSD_SILENCE_BYTE; 2], [DSD_SILENCE_BYTE; 2]));
        }
    }

    /// Packs interleaved stereo DSD bytes `[L0, L1, R0, R1, ...]` into DoP words.
    pub fn pack_bytes(&mut self, left_bytes: &[u8], right_bytes: &[u8], out: &mut Vec<[u32; 2]>) {
        let pairs = left_bytes.len().min(right_bytes.len()) / 2;
        out.reserve(pairs);
        for i in 0..pairs {
            let l = [left_bytes[i * 2], left_bytes[i * 2 + 1]];
            let r = [right_bytes[i * 2], right_bytes[i * 2 + 1]];
            out.push(self.pack_stereo_word(l, r));
        }
    }
}

/// Clean-room 64-bit DSD-to-PCM decimator: 8-bit boxcar per byte, then a Blackman-windowed sinc FIR
/// (cutoff 26 kHz at 88.2 kHz output, < 0.1 dB droop at 20 kHz) evaluated only at every `decim_bytes`-th byte.
/// Auto-inserted whenever DSP or software volume is enabled on DSD so DoP markers are never corrupted.
#[derive(Debug, Clone)]
pub struct DsdToPcm64 {
    decim_bytes: usize,
    lut: [f64; 256],
    taps: Vec<f64>,
    /// Per-channel byte history stored twice (`hist[pos]` and `hist[pos + len]`) so the FIR reads one contiguous slice.
    hist: [Vec<f64>; 2],
    pos: usize,
    phase: usize,
}

impl DsdToPcm64 {
    /// `decim_bytes = 4` turns DSD64 (2.8224 MHz = 352.8 kB/s) into 88.2 kHz PCM; DSD128 uses `8`.
    pub fn new(decim_bytes: usize) -> Self {
        let mut lut = [0.0_f64; 256];
        for (byte_val, slot) in lut.iter_mut().enumerate() {
            let ones = (byte_val as u8).count_ones() as f64;
            // Each 1-bit is +1.0, each 0-bit is -1.0 -> average of 8 bits in [-1.0, +1.0].
            *slot = (2.0 * ones - 8.0) / 8.0;
        }
        let decim_bytes = decim_bytes.max(1);
        let n = 48 * decim_bytes + 1;
        let fc = (26_000.0 / 88_200.0) / decim_bytes as f64;
        let mid = (n / 2) as f64;
        let mut taps: Vec<f64> = (0..n)
            .map(|i| {
                let x = i as f64 - mid;
                let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * x).sin() / (PI * x) };
                let t = 2.0 * PI * i as f64 / (n - 1) as f64;
                sinc * (0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos())
            })
            .collect();
        let sum: f64 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self { decim_bytes, lut, taps, hist: [vec![0.0; 2 * n], vec![0.0; 2 * n]], pos: 0, phase: 0 }
    }

    pub fn reset(&mut self) {
        self.hist.iter_mut().for_each(|h| h.fill(0.0));
        self.pos = 0;
        self.phase = 0;
    }

    /// Pushes DSD silence through the filter so the last real samples reach the output (call once, at the end of a stream).
    pub fn flush(&mut self, out: &mut Vec<[f64; 2]>) {
        let silence = vec![DSD_SILENCE_BYTE; self.taps.len() / 2 + self.decim_bytes];
        self.decimate_stereo(&silence, &silence, out);
    }

    /// Decimates equal-length channel DSD byte slices into interleaved stereo `f64` PCM.
    pub fn decimate_stereo(&mut self, left: &[u8], right: &[u8], out: &mut Vec<[f64; 2]>) {
        let len = self.taps.len();
        out.reserve(left.len().min(right.len()) / self.decim_bytes);
        for (&l, &r) in left.iter().zip(right) {
            for (h, b) in self.hist.iter_mut().zip([l, r]) {
                let v = self.lut[usize::from(b)];
                h[self.pos] = v;
                h[self.pos + len] = v;
            }
            self.pos = (self.pos + 1) % len;
            self.phase += 1;
            if self.phase == self.decim_bytes {
                self.phase = 0;
                let mut y = [0.0_f64; 2];
                for (ch, h) in self.hist.iter().enumerate() {
                    // Oldest sample sits at `pos`; the FIR is symmetric so tap order does not matter.
                    let acc: f64 = h[self.pos..self.pos + len].iter().zip(&self.taps).map(|(s, t)| s * t).sum();
                    y[ch] = acc.clamp(-1.0, 1.0);
                }
                out.push(y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DsdToPcm64;
    use std::f64::consts::PI;

    /// First-order sigma-delta of a sine at DSD64, packed MSB-first into bytes.
    fn dsd_sine(freq: f64, bytes: usize) -> Vec<u8> {
        let (mut acc, mut prev, rate) = (0.0_f64, 0.0_f64, 2_822_400.0);
        (0..bytes)
            .map(|i| {
                let mut b = 0_u8;
                for k in 0..8 {
                    let x = 0.5 * (2.0 * PI * freq * (i * 8 + k) as f64 / rate).sin();
                    acc += x - prev;
                    prev = if acc >= 0.0 { 1.0 } else { -1.0 };
                    b = (b << 1) | u8::from(prev > 0.0);
                }
                b
            })
            .collect()
    }

    #[test]
    fn passband_is_flat_from_1k_to_20k() {
        let rms = |freq: f64| {
            let bytes = dsd_sine(freq, 352_800 / 4);
            let mut dec = DsdToPcm64::new(4);
            let mut out = Vec::new();
            dec.decimate_stereo(&bytes, &bytes, &mut out);
            let tail = &out[out.len() / 2..];
            (tail.iter().map(|f| f[0] * f[0]).sum::<f64>() / tail.len() as f64).sqrt()
        };
        let db = 20.0 * (rms(20_000.0) / rms(1_000.0)).log10();
        assert!(db.abs() < 1.0, "20 kHz vs 1 kHz response differs by {db:.2} dB");
    }

    #[test]
    fn flush_emits_the_filter_tail_at_full_level() {
        let bytes = dsd_sine(1_000.0, 352_800 / 4);
        let mut dec = DsdToPcm64::new(4);
        let mut out = Vec::new();
        dec.decimate_stereo(&bytes, &bytes, &mut out);
        let before = out.len();
        dec.flush(&mut out);
        assert!(out.len() >= before + 24, "the 49-tap tail is emitted");
        let peak = out[before - 4..before + 8].iter().map(|f| f[0].abs()).fold(0.0, f64::max);
        assert!(peak > 0.2, "the last real samples are not cut off: peak {peak}");
    }
}
