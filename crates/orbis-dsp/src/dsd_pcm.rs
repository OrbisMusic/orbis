/// DoP Open Standard v1.1 constants: alternating `0x05` / `0xFA` markers and `0x69` silence.
pub const DOP_MARKER_EVEN: u8 = 0x05;
pub const DOP_MARKER_ODD: u8 = 0xFA;
pub const DSD_SILENCE_BYTE: u8 = 0x69;

/// Packs 1-bit DSD bytes (2 bytes = 16 DSD bits per channel per PCM frame) into 24-bit-in-32-bit DoP v1.1 words.
#[derive(Debug, Clone)]
pub struct DoPPacker {
    odd_frame: bool,
}

impl Default for DoPPacker {
    fn default() -> Self {
        Self { odd_frame: false }
    }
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
        let m = if self.odd_frame {
            DOP_MARKER_ODD
        } else {
            DOP_MARKER_EVEN
        };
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

/// Clean-room 64-bit DSD-to-PCM decimator (8:1 per byte -> 32:1 / 64:1 low-pass decimation into `f64` PCM).
/// Auto-inserted whenever DSP or software volume is enabled on DSD so DoP markers are never corrupted.
#[derive(Debug, Clone)]
pub struct DsdToPcm64 {
    lsb_first: bool,
    decim_bytes: usize,
    lut: [f64; 256],
    lpf_z1: [f64; 2],
    lpf_z2: [f64; 2],
}

impl DsdToPcm64 {
    /// `decim_bytes = 4` turns DSD64 (2.8224 MHz = 352.8 kB/s) into 88.2 kHz PCM; `8` -> 44.1 kHz.
    pub fn new(lsb_first: bool, decim_bytes: usize) -> Self {
        let mut lut = [0.0_f64; 256];
        for (byte_val, slot) in lut.iter_mut().enumerate() {
            let ones = (byte_val as u8).count_ones() as f64;
            // Each 1-bit is +1.0, each 0-bit is -1.0 -> average of 8 bits in [-1.0, +1.0].
            *slot = (2.0 * ones - 8.0) / 8.0;
        }
        Self {
            lsb_first,
            decim_bytes: decim_bytes.max(1),
            lut,
            lpf_z1: [0.0; 2],
            lpf_z2: [0.0; 2],
        }
    }

    pub fn is_lsb_first(&self) -> bool {
        self.lsb_first
    }

    pub fn reset(&mut self) {
        self.lpf_z1 = [0.0; 2];
        self.lpf_z2 = [0.0; 2];
    }

    /// Decimates equal-length channel DSD byte slices into interleaved stereo `f64` PCM.
    pub fn decimate_stereo(&mut self, left: &[u8], right: &[u8], out: &mut Vec<[f64; 2]>) {
        let step = self.decim_bytes;
        let frames = left.len().min(right.len()) / step;
        out.reserve(frames);
        let inv = 1.0 / (step as f64);
        // 2-stage ultrasonic noise-shaping low-pass smoothing (attenuates >24kHz DSD quantization noise).
        const ALPHA: f64 = 0.55;
        for f in 0..frames {
            let base = f * step;
            let mut sum_l = 0.0_f64;
            let mut sum_r = 0.0_f64;
            for k in 0..step {
                sum_l += self.lut[usize::from(left[base + k])];
                sum_r += self.lut[usize::from(right[base + k])];
            }
            let raw = [sum_l * inv, sum_r * inv];
            let mut y = [0.0_f64; 2];
            for ch in 0..2 {
                self.lpf_z1[ch] += ALPHA * (raw[ch] - self.lpf_z1[ch]);
                self.lpf_z2[ch] += ALPHA * (self.lpf_z1[ch] - self.lpf_z2[ch]);
                y[ch] = self.lpf_z2[ch].clamp(-1.0, 1.0);
            }
            out.push(y);
        }
    }
}
