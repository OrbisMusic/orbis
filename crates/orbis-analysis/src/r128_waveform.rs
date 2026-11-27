use anyhow::Result;
use ebur128::{EbuR128, Mode};

/// Computes ITU-R BS.1770-4 / EBU R128 Integrated Loudness (LUFS), True Peak (dBTP),
/// Loudness Range (LRA in LU), and a 256-band RMS/peak envelope waveform.
pub fn analyze_r128_and_waveform(interleaved: &[f32], sample_rate: u32) -> Result<(f32, f32, f32, Vec<u8>)> {
    let sr = sample_rate.max(8_000);
    let mut meter = EbuR128::new(2, sr, Mode::I | Mode::TRUE_PEAK | Mode::LRA)?;
    if !interleaved.is_empty() {
        let aligned = (interleaved.len() / 2) * 2;
        meter.add_frames_f32(&interleaved[..aligned])?;
    }

    let lufs = meter
        .loudness_global()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(-70.0) as f32;
    let tp_lin = meter
        .true_peak(0)
        .unwrap_or(0.0)
        .max(meter.true_peak(1).unwrap_or(0.0));
    let true_peak_dbtp = if tp_lin <= 1e-6 {
        -96.0
    } else {
        (20.0 * tp_lin.log10()).clamp(-96.0, 12.0) as f32
    };
    let lra = meter
        .loudness_range()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0) as f32;

    let waveform = compute_waveform_256(interleaved);
    Ok((lufs, true_peak_dbtp, lra, waveform))
}

pub fn compute_waveform_256(interleaved: &[f32]) -> Vec<u8> {
    const BANDS: usize = 256;
    let frames = interleaved.len() / 2;
    if frames == 0 {
        return vec![0; BANDS];
    }
    let mut raw = vec![0.0_f32; BANDS];
    let mut global_max = 1e-6_f32;
    for (b, slot) in raw.iter_mut().enumerate() {
        let start = (b * frames) / BANDS;
        let end = (((b + 1) * frames) / BANDS).max(start + 1).min(frames);
        let mut sum_sq = 0.0_f32;
        let mut peak = 0.0_f32;
        for f in start..end {
            let l = interleaved[f * 2].abs();
            let r = interleaved[f * 2 + 1].abs();
            let m = 0.5 * (l + r);
            sum_sq += m * m;
            peak = peak.max(l.max(r));
        }
        let rms = (sum_sq / (end - start).max(1) as f32).sqrt();
        let val = 0.65 * rms + 0.35 * peak;
        global_max = global_max.max(val);
        *slot = val;
    }
    raw.into_iter()
        .map(|v| ((v / global_max) * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect()
}
