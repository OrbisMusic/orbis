use orbis_dsp::convolution::{Complex64, fft_radix2};
use std::f64::consts::PI;

const FFT_SIZE: usize = 512;
const HOP_SIZE: usize = 512;
const MEL_BANDS: usize = 32;

/// Computes an L2-normalized 64-D acoustic embedding `[32 Log-Mel Mean + 32 Log-Mel StdDev]`
/// following Davis & Mermelstein (1980) triangular Mel filterbanks.
pub fn compute_mel_64(interleaved: &[f32], sample_rate: u32) -> Vec<f32> {
    let sr = f64::from(sample_rate.max(8_000));
    let frames = interleaved.len() / 2;
    if frames < FFT_SIZE {
        return vec![0.0; MEL_BANDS * 2];
    }

    let filters = build_mel_filterbank(sr, FFT_SIZE, MEL_BANDS);
    let hann: Vec<f64> = (0..FFT_SIZE)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f64 / (FFT_SIZE - 1) as f64).cos()))
        .collect();

    let mut mean = [0.0_f64; MEL_BANDS];
    let mut m2 = [0.0_f64; MEL_BANDS];
    let mut n_windows = 0_u64;
    let mut work = vec![Complex64::default(); FFT_SIZE];
    let mut mag_sq = vec![0.0_f64; FFT_SIZE / 2 + 1];

    // Stride to cap work on very long tracks while preserving global timbre + dynamics.
    let total_windows = (frames - FFT_SIZE) / HOP_SIZE + 1;
    let window_stride = (total_windows / 512).max(1);

    let mut w_idx = 0_usize;
    let mut pos = 0_usize;
    while pos + FFT_SIZE <= frames {
        if w_idx % window_stride == 0 {
            for i in 0..FFT_SIZE {
                let idx = (pos + i) * 2;
                let mono = 0.5 * (f64::from(interleaved[idx]) + f64::from(interleaved[idx + 1]));
                work[i] = Complex64::new(mono * hann[i], 0.0);
            }
            fft_radix2(&mut work, false);
            for (k, slot) in mag_sq.iter_mut().enumerate() {
                *slot = work[k].re * work[k].re + work[k].im * work[k].im;
            }
            n_windows += 1;
            let n_f = n_windows as f64;
            for b in 0..MEL_BANDS {
                let mut energy = 1e-10_f64;
                for &(bin, weight) in &filters[b] {
                    energy += mag_sq[bin] * weight;
                }
                let val = energy.ln();
                let delta = val - mean[b];
                mean[b] += delta / n_f;
                m2[b] += delta * (val - mean[b]);
            }
        }
        w_idx += 1;
        pos += HOP_SIZE;
    }

    let mut vec64 = vec![0.0_f32; MEL_BANDS * 2];
    let denom = n_windows.max(1) as f64;
    let mut norm_sq = 0.0_f64;
    for b in 0..MEL_BANDS {
        let m = mean[b];
        let sd = (m2[b] / denom).max(0.0).sqrt();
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
            ((fft_size as f64 + 1.0) * hz / sr).floor().clamp(0.0, (fft_size / 2) as f64) as usize
        })
        .collect();

    let mut filters = Vec::with_capacity(bands);
    for b in 0..bands {
        let (left, center, right) = (bins[b], bins[b + 1], bins[b + 2]);
        let mut weights = Vec::new();
        if center > left {
            for k in left..=center {
                let w = (k - left) as f64 / (center - left) as f64;
                if w > 0.0 { weights.push((k, w)); }
            }
        }
        if right > center {
            for k in (center + 1)..=right {
                let w = (right - k) as f64 / (right - center) as f64;
                if w > 0.0 { weights.push((k, w)); }
            }
        }
        if weights.is_empty() {
            weights.push((center.min(fft_size / 2), 1.0));
        }
        filters.push(weights);
    }
    filters
}
