use crate::Result;
use ebur128::{EbuR128, Mode};

/// Streaming ITU-R BS.1770-4 / EBU R128 loudness + compact 256-band waveform accumulator
/// (constant small memory footprint regardless of track length).
pub struct StreamingR128Waveform {
    meter: EbuR128,
    sample_rate: u32,
    blocks: Vec<(f32, f32, usize)>,
    /// Frames per block: doubles each time `blocks` reaches `MAX_BLOCKS`, so a long file keeps a fixed size.
    block_frames: usize,
}

/// About 1 MB of blocks. shortcut: past ~54 hours at 44.1 kHz a block outgrows the 3 s DR window; cap longer files then.
const MAX_BLOCKS: usize = 65_536;

impl StreamingR128Waveform {
    pub fn new(sample_rate: u32) -> Result<Self> {
        let sr = sample_rate.max(8_000);
        let meter = EbuR128::new(2, sr, Mode::I | Mode::TRUE_PEAK | Mode::LRA)?;
        Ok(Self { meter, sample_rate: sr, blocks: Vec::new(), block_frames: 256 })
    }

    pub fn push_interleaved(&mut self, interleaved: &[f32]) -> Result<()> {
        let frames = interleaved.len() / 2;
        if frames == 0 {
            return Ok(());
        }
        self.meter.add_frames_f32(&interleaved[..frames * 2])?;
        self.push_waveform_only(interleaved);
        Ok(())
    }

    /// Feeds only the waveform/DR micro-blocks (no loudness metering), e.g. past the loudness analysis cap.
    pub fn push_waveform_only(&mut self, interleaved: &[f32]) {
        let frames = interleaved.len() / 2;
        // Measured over 256-frame micro-blocks, folded into blocks of `block_frames`.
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
            match self.blocks.last_mut() {
                Some(last) if last.2 < self.block_frames => {
                    last.0 += sum_sq;
                    last.1 = last.1.max(peak);
                    last.2 += end - pos;
                }
                _ => self.blocks.push((sum_sq, peak, end - pos)),
            }
            if self.blocks.len() >= MAX_BLOCKS {
                // Sums and counts add, peaks take the max: DR and the waveform read the same file, coarser.
                self.blocks = self.blocks.chunks(2).map(|p| p.iter().fold((0.0, 0.0_f32, 0), |a, b| (a.0 + b.0, a.1.max(b.1), a.2 + b.2))).collect();
                self.block_frames *= 2;
            }
            pos = end;
        }
    }

    pub fn finish_with_dr(self) -> (f32, f32, f32, Option<f32>, Vec<u8>) {
        let lufs = self.meter.loudness_global().ok().filter(|v| v.is_finite()).unwrap_or(-70.0) as f32;
        // The meter stops at the loudness cap; the micro-blocks span the whole file, so a peak past the cap still counts (a quiet start must not hide a loud finale).
        let whole_file_peak = self.blocks.iter().map(|b| b.1).fold(0.0_f32, f32::max);
        let tp_lin = self.meter.true_peak(0).unwrap_or(0.0).max(self.meter.true_peak(1).unwrap_or(0.0)).max(f64::from(whole_file_peak));
        let true_peak_dbtp = if tp_lin <= 1e-6 { -96.0 } else { (20.0 * tp_lin.log10()).clamp(-96.0, 12.0) as f32 };
        let lra = self.meter.loudness_range().ok().filter(|v| v.is_finite()).unwrap_or(0.0) as f32;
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
            // TT-DR: sqrt(2 * mean square), so a full-scale sine scores DR 0.
            let rms = (2.0 * sq_acc / cnt_acc as f64).sqrt();
            if rms > 1e-6 && pk_acc > 1e-6 {
                win_rms.push(rms);
                win_peaks.push(pk_acc);
            }
            (sq_acc, pk_acc, cnt_acc) = (0.0, 0.0, 0);
        }
    }
    if cnt_acc > 0 && win_rms.is_empty() {
        // TT-DR: sqrt(2 * mean square), so a full-scale sine scores DR 0.
        let rms = (2.0 * sq_acc / cnt_acc as f64).sqrt();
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
    raw.into_iter().map(|v| ((v / global_max) * 255.0).round().clamp(0.0, 255.0) as u8).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{MAX_BLOCKS, StreamingR128Waveform, compute_dr_score};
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
        assert!(dr_dyn > 10.0, "dynamic transient audio should score DR10+, got {dr_dyn}");
        assert!(compute_dr_score(&[], sr).is_none());
    }

    #[test]
    fn a_long_file_keeps_a_bounded_block_list() {
        let mut w = StreamingR128Waveform::new(44_100).unwrap();
        let chunk = vec![0.25_f32; 1 << 21]; // 2^20 frames
        // Four times the frames the cap holds at 256 frames a block.
        for _ in 0..(MAX_BLOCKS * 256 * 4 / (1 << 20)) {
            w.push_waveform_only(&chunk);
        }
        assert!(w.blocks.len() < MAX_BLOCKS);
        assert_eq!(w.blocks.iter().map(|b| b.2).sum::<usize>(), MAX_BLOCKS * 256 * 4, "no frame is lost");
        assert!(w.finish_with_dr().4.iter().all(|&b| b == 255), "a flat signal stays flat");
    }
}
