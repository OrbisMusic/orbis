use anyhow::Result;
use ebur128::{EbuR128, Mode};

/// Streaming ITU-R BS.1770-4 / EBU R128 loudness + compact 256-band waveform accumulator
/// (constant small memory footprint regardless of track length).
pub struct StreamingR128Waveform {
    meter: EbuR128,
    blocks: Vec<(f32, f32, usize)>,
}

impl StreamingR128Waveform {
    pub fn new(sample_rate: u32) -> Result<Self> {
        let sr = sample_rate.max(8_000);
        let meter = EbuR128::new(2, sr, Mode::I | Mode::TRUE_PEAK | Mode::LRA)?;
        Ok(Self {
            meter,
            blocks: Vec::new(),
        })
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
        let waveform = fold_blocks_to_256(&self.blocks);
        (lufs, true_peak_dbtp, lra, waveform)
    }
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
pub fn analyze_r128_and_waveform(
    interleaved: &[f32],
    sample_rate: u32,
) -> Result<(f32, f32, f32, Vec<u8>)> {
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
