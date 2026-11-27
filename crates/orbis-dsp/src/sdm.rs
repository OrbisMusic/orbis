use crate::dsd_pcm::DoPPacker;

/// Unconditionally stable 3rd-order CIFB 1-bit Sigma-Delta Modulator (SACD 50% modulation index)
/// converting stereo carrier-rate PCM (`176.4 kHz` -> DSD64, `352.8 kHz` -> DSD128) into DoP v1.1 24-bit words.
#[derive(Debug, Clone)]
struct ChannelSdm {
    i1: f64,
    i2: f64,
    i3: f64,
    prev_in: f64,
}

impl Default for ChannelSdm {
    fn default() -> Self {
        Self { i1: 0.0, i2: 0.0, i3: 0.0, prev_in: 0.0 }
    }
}

impl ChannelSdm {
    #[inline]
    fn step_bit(&mut self, x: f64) -> u8 {
        // 3rd-order CIFB with conservative gain scaling (c1=0.5, c2=0.25, c3=0.125) and saturation guards
        // to stay unconditionally stable across 0 dBFS transients.
        let y = if self.i3 >= 0.0 { 1.0 } else { -1.0 };
        self.i1 = (self.i1 + 0.5 * (x - y)).clamp(-2.0, 2.0);
        self.i2 = (self.i2 + 0.25 * (self.i1 - y)).clamp(-2.0, 2.0);
        self.i3 = (self.i3 + 0.125 * (self.i2 - y)).clamp(-2.0, 2.0);
        if y > 0.0 { 1 } else { 0 }
    }

    /// 16x linear oversampling + 1-bit noise-shaping producing 2 MSB-first DSD bytes (16 bits) per carrier PCM sample.
    #[inline]
    fn modulate_frame_16x(&mut self, sample: f64) -> [u8; 2] {
        // Apply SACD-standard 50% modulation headroom (-6 dB) to prevent loop overload on 0 dBFS masters.
        let target = if sample.is_finite() { sample.clamp(-1.0, 1.0) * 0.5 } else { 0.0 };
        let start = self.prev_in;
        self.prev_in = target;
        let delta = (target - start) * (1.0 / 16.0);
        let mut word: u16 = 0;
        for step in 1..=16 {
            let x = start + delta * step as f64;
            word = (word << 1) | u16::from(self.step_bit(x));
        }
        word.to_be_bytes()
    }
}

/// Stereo real-time PCM -> DSD64/DSD128 DoP v1.1 modulator (`176.4 kHz` -> DSD64, `352.8 kHz` -> DSD128).
/// Marker alternation (`0x05`/`0xFA`) is owned by the caller's single shared `DoPPacker` across barriers and seeks.
#[derive(Debug, Default)]
pub struct StereoSdm {
    ch_l: ChannelSdm,
    ch_r: ChannelSdm,
}

impl StereoSdm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.ch_l = ChannelSdm::default();
        self.ch_r = ChannelSdm::default();
    }

    /// Modulates interleaved stereo `f32` PCM frames (at `176.4 kHz` or `352.8 kHz`) into DoP v1.1 24-bit `[L, R]` words.
    pub fn modulate_stereo_f32_to_dop(&mut self, interleaved: &[f32], packer: &mut DoPPacker, out_words: &mut Vec<[u32; 2]>) {
        out_words.clear();
        out_words.reserve(interleaved.len() / 2);
        for pair in interleaved.as_chunks::<2>().0 {
            let bl = self.ch_l.modulate_frame_16x(f64::from(pair[0]));
            let br = self.ch_r.modulate_frame_16x(f64::from(pair[1]));
            packer.pack_bytes(&bl, &br, out_words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StereoSdm;
    use crate::dsd_pcm::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker, DsdToPcm64};
    use std::f64::consts::PI;

    #[test]
    fn sdm_modulates_sine_to_valid_dop_and_preserves_marker_cadence_across_barriers_and_seeks() {
        let carrier_rate = 176_400.0_f64;
        let frames = 2_048_usize;
        let mut pcm_in = vec![0.0_f32; frames * 2];
        for i in 0..frames {
            let s = (2.0 * PI * 1_000.0 * i as f64 / carrier_rate).sin() as f32 * 0.6;
            pcm_in[i * 2] = s;
            pcm_in[i * 2 + 1] = -s;
        }
        let mut packer = DoPPacker::new();
        // Simulate an odd-frame (3 frames) DrainBarrier preceding SDM modulation.
        let mut barrier_words = Vec::new();
        packer.pack_bytes(&[DSD_SILENCE_BYTE; 6], &[DSD_SILENCE_BYTE; 6], &mut barrier_words);
        assert_eq!((barrier_words[2][0] >> 16) as u8, DOP_MARKER_EVEN);

        let mut sdm = StereoSdm::new();
        let mut dop = Vec::new();
        sdm.modulate_stereo_f32_to_dop(&pcm_in, &mut packer, &mut dop);
        assert_eq!(dop.len(), frames);
        // Must continue strictly with ODD after 3 EVEN/ODD/EVEN barrier frames.
        assert_eq!((dop[0][0] >> 16) as u8, DOP_MARKER_ODD);
        assert_eq!((dop[1][0] >> 16) as u8, DOP_MARKER_EVEN);

        // Seeking resets SDM integrators while keeping strict alternating DoP marker cadence.
        let last_marker = (dop[frames - 1][0] >> 16) as u8;
        sdm.reset();
        let mut after_seek = Vec::new();
        sdm.modulate_stereo_f32_to_dop(&pcm_in[..8], &mut packer, &mut after_seek);
        assert_ne!((after_seek[0][0] >> 16) as u8, last_marker);

        // Extract DSD bytes from DoP words and decimate back to PCM via DsdToPcm64 (4x -> 88.2 kHz).
        let mut dsd_l = Vec::with_capacity(frames * 2);
        let mut dsd_r = Vec::with_capacity(frames * 2);
        for &[wl, wr] in &dop {
            dsd_l.push(((wl >> 8) & 0xFF) as u8);
            dsd_l.push((wl & 0xFF) as u8);
            dsd_r.push(((wr >> 8) & 0xFF) as u8);
            dsd_r.push((wr & 0xFF) as u8);
        }
        let mut dec = DsdToPcm64::new(false, 4);
        let mut recovered = Vec::new();
        dec.decimate_stereo(&dsd_l, &dsd_r, &mut recovered);
        assert!(recovered.len() > 200);
        let mut corr = 0.0_f64;
        let mut energy = 0.0_f64;
        for &[l, r] in recovered.iter().skip(64) {
            assert!(l.is_finite() && r.is_finite());
            corr += l * (-r);
            energy += l * l;
        }
        assert!(energy > 5.0 && corr / energy.max(1e-9) > 0.85, "recovered stereo tone should stay phase-coherent: energy={energy}, corr={corr}");
    }
}
