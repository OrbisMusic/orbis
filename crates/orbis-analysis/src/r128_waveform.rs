use anyhow::Result;
use ebur128::{EbuR128, Mode};

/// Streaming ITU-R BS.1770-4 / EBU R128 loudness + compact 256-band waveform accumulator
/// (constant small memory footprint regardless of track length).
pub struct StreamingR128Waveform {
    meter: EbuR128,
    sample_rate: u32,
    blocks: Vec<(f32, f32, usize)>,
}

impl StreamingR128Waveform {
    pub fn new(sample_rate: u32) -> Result<Self> {
        let sr = sample_rate.max(8_000);
        let meter = EbuR128::new(2, sr, Mode::I | Mode::TRUE_PEAK | Mode::LRA)?;
        Ok(Self { meter, sample_rate: sr, blocks: Vec::new() })
    }

    pub fn push_interleaved(&mut self, interleaved: &[f32]) -> Result<()> {
        let frames = interleaved.len() / 2;
        if frames == 0 {
            return Ok(());
        }
        self.meter.add_frames_f32(&interleaved[..frames * 2])?;
        // Store compact 256-frame micro-blocks (~16 bytes/5.8ms -> < 1 MB even for 1-hour tracks).
        const BLOCK_FRAMES: usize = 256;
        let mut pos = 0_usize;
        while pos < frames {
            let end = (pos + BLOCK_FRAMES).min(frames);
            let mut sum_sq = 0.0_f32;
            let mut peak = 0.0_f32;
            for f in pos..end {
                let l = interleaved[f * 2].abs();
                let r = interleaved[f * 2 + 1].abs();
                let m = 0.5 * (l + r);
                sum_sq += m * m;
                peak = peak.max(l.max(r));
            }
            self.blocks.push((sum_sq, peak, end - pos));
            pos = end;
        }
        Ok(())
    }

    pub fn finish(self) -> (f32, f32, f32, Vec<u8>) {
        let (lufs, tp, lra, _, waveform) = self.finish_with_dr();
        (lufs, tp, lra, waveform)
    }

    pub fn finish_with_dr(self) -> (f32, f32, f32, Option<f32>, Vec<u8>) {
        let lufs = self
            .meter
            .loudness_global()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(-70.0) as f32;
        let tp_lin = self
            .meter
            .true_peak(0)
            .unwrap_or(0.0)
            .max(self.meter.true_peak(1).unwrap_or(0.0));
        let true_peak_dbtp = if tp_lin <= 1e-6 {
            -96.0
        } else {
            (20.0 * tp_lin.log10()).clamp(-96.0, 12.0) as f32
        };
        let lra = self
            .meter
            .loudness_range()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0) as f32;
        let dr = compute_dr_score(&self.blocks, self.sample_rate);
        let waveform = fold_blocks_to_256(&self.blocks);
        (lufs, true_peak_dbtp, lra, dr, waveform)
    }
}

/// Computes audiophile Dynamic Range (TT-DR style: 2nd-highest 3-second peak vs top-20% 3-second RMS in dB).
pub fn compute_dr_score(blocks: &[(f32, f32, usize)], sample_rate: u32) -> Option<f32> {
    if blocks.is_empty() {
        return None;
    }
    let window_frames = (sample_rate.max(8_000) as usize) * 3;
    let mut win_rms = Vec::new();
    let mut win_peaks = Vec::new();
    let (mut sq_acc, mut pk_acc, mut cnt_acc) = (0.0_f64, 0.0_f64, 0_usize);
    for &(sq, pk, cnt) in blocks {
        sq_acc += f64::from(sq);
        pk_acc = pk_acc.max(f64::from(pk));
        cnt_acc += cnt;
        if cnt_acc >= window_frames {
            let rms = (sq_acc / cnt_acc as f64).sqrt();
            if rms > 1e-6 && pk_acc > 1e-6 {
                win_rms.push(rms);
                win_peaks.push(pk_acc);
            }
            (sq_acc, pk_acc, cnt_acc) = (0.0, 0.0, 0);
        }
    }
    if cnt_acc > 0 && win_rms.is_empty() {
        let rms = (sq_acc / cnt_acc as f64).sqrt();
        if rms > 1e-6 && pk_acc > 1e-6 {
            win_rms.push(rms);
            win_peaks.push(pk_acc);
        }
    }
    if win_rms.is_empty() {
        return None;
    }
    win_peaks.sort_by(|a, b| b.total_cmp(a));
    win_rms.sort_by(|a, b| b.total_cmp(a));
    let ref_peak = if win_peaks.len() >= 2 { win_peaks[1] } else { win_peaks[0] };
    let top_n = ((win_rms.len() as f64 * 0.2).ceil() as usize).clamp(1, win_rms.len());
    let mean_sq_top: f64 = win_rms[..top_n].iter().map(|r| r * r).sum::<f64>() / top_n as f64;
    let ref_rms = mean_sq_top.sqrt().max(1e-9);
    Some((20.0 * (ref_peak / ref_rms).log10()).clamp(0.0, 30.0) as f32)
}

fn fold_blocks_to_256(blocks: &[(f32, f32, usize)]) -> Vec<u8> {
    const BANDS: usize = 256;
    if blocks.is_empty() {
        return vec![0; BANDS];
    }
    let n = blocks.len();
    let mut raw = vec![0.0_f32; BANDS];
    let mut global_max = 1e-6_f32;
    for (b, slot) in raw.iter_mut().enumerate() {
        let start = (b * n) / BANDS;
        let end = (((b + 1) * n) / BANDS).max(start + 1).min(n);
        let mut sum_sq = 0.0_f32;
        let mut peak = 0.0_f32;
        let mut count = 0_usize;
        for &(sq, pk, cnt) in &blocks[start..end] {
            sum_sq += sq;
            peak = peak.max(pk);
            count += cnt;
        }
        let rms = (sum_sq / count.max(1) as f32).sqrt();
        let val = 0.65 * rms + 0.35 * peak;
        global_max = global_max.max(val);
        *slot = val;
    }
    raw.into_iter()
        .map(|v| ((v / global_max) * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect()
}

/// Computes ITU-R BS.1770-4 / EBU R128 Integrated Loudness (LUFS), True Peak (dBTP),
/// Loudness Range (LRA in LU), and a 256-band RMS/peak envelope waveform.
pub fn analyze_r128_and_waveform(interleaved: &[f32], sample_rate: u32) -> Result<(f32, f32, f32, Vec<u8>)> {
    let mut acc = StreamingR128Waveform::new(sample_rate)?;
    acc.push_interleaved(interleaved)?;
    let (lufs, tp, lra, _) = acc.finish();
    Ok((lufs, tp, lra, compute_waveform_256(interleaved)))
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

#[cfg(test)]
mod tests {
    use super::{StreamingR128Waveform, compute_dr_score};
    use std::f32::consts::PI;

    #[test]
    fn dynamic_range_distinguishes_compressed_from_dynamic_audio() {
        // Constant clipped/brickwalled sine (crest ~3 dB) vs impulsive transient audio (DR > 12).
        let sr = 44_100_u32;
        let mut loud = StreamingR128Waveform::new(sr).unwrap();
        let mut dyn_acc = StreamingR128Waveform::new(sr).unwrap();
        let n_frames = sr as usize * 6;
        let mut buf_loud = vec![0.0_f32; n_frames * 2];
        let mut buf_dyn = vec![0.0_f32; n_frames * 2];
        for i in 0..n_frames {
            let s = (2.0 * PI * 440.0 * i as f32 / sr as f32).sin();
            buf_loud[i * 2] = s.signum() * 0.95;
            buf_loud[i * 2 + 1] = s.signum() * 0.95;
            let amp = if i % 4410 < 120 { 0.95 } else { 0.08 };
            buf_dyn[i * 2] = s * amp;
            buf_dyn[i * 2 + 1] = s * amp;
        }
        loud.push_interleaved(&buf_loud).unwrap();
        dyn_acc.push_interleaved(&buf_dyn).unwrap();
        let dr_loud = loud.finish_with_dr().3.expect("loud dr");
        let dr_dyn = dyn_acc.finish_with_dr().3.expect("dynamic dr");
        assert!(dr_loud < 3.0, "square-like brickwall should have low DR, got {dr_loud}");
        assert!(dr_dyn > 12.0, "dynamic transient audio should score DR12+, got {dr_dyn}");
        assert!(compute_dr_score(&[], sr).is_none());
    }
}
