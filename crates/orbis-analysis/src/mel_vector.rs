use orbis_dsp::convolution::{Complex64, fft_radix2};
use std::f64::consts::PI;

const FFT_SIZE: usize = 512;
const HOP_SIZE: usize = 512;
const MEL_BANDS: usize = 32;

/// Streaming Welford accumulator for 64-D Log-Mel embeddings (`[32 mean + 32 stddev]`),
/// processing decoded chunks in O(1) RAM without buffering the whole track.
pub struct StreamingMel64 {
    filters: Vec<Vec<(usize, f64)>>,
    hann: Vec<f64>,
    work: Vec<Complex64>,
    mag_sq: Vec<f64>,
    mono_buf: Vec<f64>,
    mean: [f64; MEL_BANDS],
    m2: [f64; MEL_BANDS],
    window_index: usize,
    n_windows: u64,
}

impl StreamingMel64 {
    pub fn new(sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate.max(8_000));
        let filters = build_mel_filterbank(sr, FFT_SIZE, MEL_BANDS);
        let hann = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f64 / (FFT_SIZE - 1) as f64).cos()))
            .collect();
        Self {
            filters,
            hann,
            work: vec![Complex64::default(); FFT_SIZE],
            mag_sq: vec![0.0_f64; FFT_SIZE / 2 + 1],
            mono_buf: Vec::with_capacity(FFT_SIZE * 2),
            mean: [0.0; MEL_BANDS],
            m2: [0.0; MEL_BANDS],
            window_index: 0,
            n_windows: 0,
        }
    }

    pub fn push_interleaved(&mut self, interleaved: &[f32]) {
        for pair in interleaved.chunks_exact(2) {
            self.mono_buf
                .push(0.5 * (f64::from(pair[0]) + f64::from(pair[1])));
            if self.mono_buf.len() >= FFT_SIZE {
                let stride = if self.window_index < 512 { 1 } else { 8 };
                if self.window_index % stride == 0 {
                    self.process_window();
                }
                self.window_index += 1;
                self.mono_buf.drain(..HOP_SIZE);
            }
        }
    }

    fn process_window(&mut self) {
        for i in 0..FFT_SIZE {
            self.work[i] = Complex64::new(self.mono_buf[i] * self.hann[i], 0.0);
        }
        fft_radix2(&mut self.work, false);
        for (k, slot) in self.mag_sq.iter_mut().enumerate() {
            *slot = self.work[k].re * self.work[k].re + self.work[k].im * self.work[k].im;
        }
        self.n_windows += 1;
        let n_f = self.n_windows as f64;
        for b in 0..MEL_BANDS {
            let mut energy = 1e-10_f64;
            for &(bin, weight) in &self.filters[b] {
                energy += self.mag_sq[bin] * weight;
            }
            let val = energy.ln();
            let delta = val - self.mean[b];
            self.mean[b] += delta / n_f;
            self.m2[b] += delta * (val - self.mean[b]);
        }
    }

    pub fn finish(self) -> Vec<f32> {
        if self.n_windows == 0 {
            return vec![0.0; MEL_BANDS * 2];
        }
        let mut vec64 = vec![0.0_f32; MEL_BANDS * 2];
        let denom = self.n_windows as f64;
        let mut norm_sq = 0.0_f64;
        for b in 0..MEL_BANDS {
            let m = self.mean[b];
            let sd = (self.m2[b] / denom).max(0.0).sqrt();
            vec64[b] = m as f32;
            vec64[MEL_BANDS + b] = sd as f32;
            norm_sq += m * m + sd * sd;
        }
        let norm = norm_sq.sqrt().max(1e-8) as f32;
        for v in &mut vec64 {
            *v /= norm;
        }
        vec64
    }
}

/// Computes an L2-normalized 64-D acoustic embedding `[32 Log-Mel Mean + 32 Log-Mel StdDev]`
/// following Davis & Mermelstein (1980) triangular Mel filterbanks.
pub fn compute_mel_64(interleaved: &[f32], sample_rate: u32) -> Vec<f32> {
    let mut acc = StreamingMel64::new(sample_rate);
    acc.push_interleaved(interleaved);
    acc.finish()
}

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10.0_f64.powf(mel / 2595.0) - 1.0)
}

fn build_mel_filterbank(sr: f64, fft_size: usize, bands: usize) -> Vec<Vec<(usize, f64)>> {
    let f_min = 30.0;
    let f_max = (sr * 0.48).min(16_000.0);
    let m_min = hz_to_mel(f_min);
    let m_max = hz_to_mel(f_max);
    let bins: Vec<usize> = (0..=(bands + 1))
        .map(|i| {
            let mel = m_min + (m_max - m_min) * (i as f64) / ((bands + 1) as f64);
            let hz = mel_to_hz(mel);
            ((fft_size as f64 + 1.0) * hz / sr)
                .floor()
                .clamp(0.0, (fft_size / 2) as f64) as usize
        })
        .collect();

    let mut filters = Vec::with_capacity(bands);
    for b in 0..bands {
        let (left, center, right) = (bins[b], bins[b + 1], bins[b + 2]);
        let mut weights = Vec::new();
        if center > left {
            for k in left..=center {
                let w = (k - left) as f64 / (center - left) as f64;
                if w > 0.0 {
                    weights.push((k, w));
                }
            }
        }
        if right > center {
            for k in (center + 1)..=right {
                let w = (right - k) as f64 / (right - center) as f64;
                if w > 0.0 {
                    weights.push((k, w));
                }
            }
        }
        if weights.is_empty() {
            weights.push((center.min(fft_size / 2), 1.0));
        }
        filters.push(weights);
    }
    filters
}
