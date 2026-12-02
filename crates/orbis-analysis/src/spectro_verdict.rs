use crate::spectrogram::Spectrogram;

/// What the library says the file is.
#[derive(Debug, Clone, Copy)]
pub struct Claims {
    pub sample_rate: u32,
    pub bit_depth: u8,
    pub is_lossy: bool,
    pub is_dsd: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    Upsampled { from_hz: u32 },
    LossyOrigin { kbps_hint: &'static str },
    Padded16Bit,
    Consistent,
}

#[derive(Debug, Clone)]
pub struct Verdict {
    pub cutoff_hz: Option<u32>,
    pub sharp: bool,
    pub findings: Vec<Finding>,
}

/// Mean level a row needs over loud columns to count as content (u8 10 ≈ -115 dBFS).
const PRESENT: f32 = 10.0;
/// A column counts as music when its loudest row passes u8 128 (≈ -60 dBFS).
const LOUD: u8 = 128;
/// Drop across the edge that marks a brick-wall filter (u8 64 ≈ 30 dB).
const WALL: f32 = 64.0;

/// Reads the spectrogram for the tell-tales of upsampling, lossy transcodes and padded bit depth.
/// Natural roll-off (old analog masters) is not flagged: only a sharp wall counts.
pub fn assess(s: &Spectrogram, c: &Claims) -> Verdict {
    let (cutoff_hz, sharp) = find_cutoff(s);
    let mut findings = Vec::new();
    if let (Some(cut), true, false, false) = (cutoff_hz, sharp, c.is_dsd, c.is_lossy) {
        if c.sample_rate > 48_000 && cut <= 22_600 {
            findings.push(Finding::Upsampled { from_hz: 44_100 });
        } else if c.sample_rate > 48_000 && cut <= 24_600 {
            findings.push(Finding::Upsampled { from_hz: 48_000 });
        }
        // Separate check: a "hi-res" file built from an MP3 is both upsampled and lossy-sourced.
        if (15_500..=19_600).contains(&cut) {
            // Stops below ~19.6 kHz: genuine CD masters often wall at ~20 kHz, so 256–320 kbps sources stay unflagged.
            let kbps_hint = if cut < 16_500 { "~128" } else { "~192" };
            findings.push(Finding::LossyOrigin { kbps_hint });
        }
    }
    if !c.is_dsd && c.bit_depth >= 24 && s.fits_16bit {
        findings.push(Finding::Padded16Bit);
    }
    if findings.is_empty() {
        findings.push(Finding::Consistent);
    }
    Verdict { cutoff_hz, sharp, findings }
}

/// (upper edge of the highest row with content, whether the level falls off it like a wall).
fn find_cutoff(s: &Spectrogram) -> (Option<u32>, bool) {
    let loud: Vec<usize> = (0..s.cols).filter(|&c| (0..s.rows).any(|r| s.at(c, r) > LOUD)).collect();
    if loud.is_empty() || s.rows == 0 {
        return (None, false);
    }
    let profile: Vec<f32> = (0..s.rows).map(|r| loud.iter().map(|&c| f32::from(s.at(c, r))).sum::<f32>() / loud.len() as f32).collect();
    let Some(top) = profile.iter().rposition(|&p| p > PRESENT) else { return (None, false) };
    let row_hz = s.sample_rate as f32 / 2.0 / s.rows as f32;
    let cut = (top + 1) as f32 * row_hz;
    let band = |lo: f32, hi: f32| {
        let (a, b) = (((lo / row_hz).max(0.0)) as usize, ((hi / row_hz) as usize).min(s.rows));
        (a < b).then(|| profile[a..b].iter().sum::<f32>() / (b - a) as f32)
    };
    let sharp = match (band(cut - 1_000.0, cut - 250.0), band(cut + 250.0, cut + 1_000.0)) {
        (Some(below), Some(above)) => below - above >= WALL,
        _ => false, // content reaches Nyquist: nothing above to compare
    };
    (Some(cut.round() as u32), sharp)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ROWS: usize = 512;

    /// 40 identical columns: a loud 1 kHz row (content) plus `level(hz)` everywhere else.
    fn mat(rate: u32, level: impl Fn(f32) -> u8) -> Spectrogram {
        let nyq = rate as f32 / 2.0;
        let col: Vec<u8> = (0..ROWS)
            .map(|r| {
                let hz = (r as f32 + 0.5) / ROWS as f32 * nyq;
                if (900.0..1_100.0).contains(&hz) { 230 } else { level(hz) }
            })
            .collect();
        Spectrogram { sample_rate: rate, duration_s: 10.0, cols: 40, rows: ROWS, db: col.repeat(40), fits_16bit: false }
    }

    fn wall(at: f32) -> impl Fn(f32) -> u8 {
        move |hz| if hz < at { 140 } else { 0 }
    }

    fn pcm(rate: u32, bits: u8) -> Claims {
        Claims { sample_rate: rate, bit_depth: bits, is_lossy: false, is_dsd: false }
    }

    #[test]
    fn hires_with_wall_at_22k_is_upsampled_from_441() {
        let v = assess(&mat(96_000, wall(22_000.0)), &pcm(96_000, 24));
        assert!(v.sharp);
        assert!(v.cutoff_hz.unwrap().abs_diff(22_000) < 300, "{:?}", v.cutoff_hz);
        assert_eq!(v.findings, vec![Finding::Upsampled { from_hz: 44_100 }]);
    }

    #[test]
    fn hires_made_from_mp3_reports_both() {
        let v = assess(&mat(96_000, wall(16_000.0)), &pcm(96_000, 24));
        assert_eq!(v.findings, vec![Finding::Upsampled { from_hz: 44_100 }, Finding::LossyOrigin { kbps_hint: "~128" }]);
    }

    #[test]
    fn wall_at_24k_is_upsampled_from_48k() {
        let v = assess(&mat(192_000, wall(23_900.0)), &pcm(192_000, 24));
        assert_eq!(v.findings, vec![Finding::Upsampled { from_hz: 48_000 }]);
    }

    #[test]
    fn lossless_wall_at_16k_is_lossy_origin_128() {
        let v = assess(&mat(44_100, wall(16_000.0)), &pcm(44_100, 16));
        assert_eq!(v.findings, vec![Finding::LossyOrigin { kbps_hint: "~128" }]);
    }

    #[test]
    fn lossless_wall_at_19k_hints_192() {
        let v = assess(&mat(44_100, wall(19_000.0)), &pcm(44_100, 16));
        assert_eq!(v.findings, vec![Finding::LossyOrigin { kbps_hint: "~192" }]);
    }

    #[test]
    fn cd_master_lowpassed_at_20k_is_not_flagged_lossy() {
        // Many genuine CD masters brick-wall around 20 kHz (ADC / mastering filters).
        let v = assess(&mat(44_100, wall(20_000.0)), &pcm(44_100, 16));
        assert_eq!(v.findings, vec![Finding::Consistent]);
    }

    #[test]
    fn gentle_rolloff_is_not_flagged() {
        // Falls ~10 u8 per kHz from 10 kHz: an analog-style slope, no brick wall.
        let v = assess(&mat(96_000, |hz| (140.0 - ((hz - 10_000.0).max(0.0) / 1_000.0) * 10.0).max(0.0) as u8), &pcm(96_000, 24));
        assert!(!v.sharp);
        assert_eq!(v.findings, vec![Finding::Consistent]);
    }

    #[test]
    fn lossy_file_gets_no_cutoff_verdict() {
        let c = Claims { is_lossy: true, ..pcm(44_100, 16) };
        assert_eq!(assess(&mat(44_100, wall(16_000.0)), &c).findings, vec![Finding::Consistent]);
    }

    #[test]
    fn dsd_gets_no_verdicts() {
        let mut s = mat(88_200, wall(20_000.0));
        s.fits_16bit = true;
        let c = Claims { is_dsd: true, ..pcm(2_822_400, 1) };
        assert_eq!(assess(&s, &c).findings, vec![Finding::Consistent]);
    }

    #[test]
    fn padded_flag_only_for_claimed_24bit_pcm() {
        let mut s = mat(96_000, |_| 140);
        s.fits_16bit = true;
        assert_eq!(assess(&s, &pcm(96_000, 24)).findings, vec![Finding::Padded16Bit]);
        assert_eq!(assess(&s, &pcm(44_100, 16)).findings, vec![Finding::Consistent]);
    }

    #[test]
    fn genuine_hires_is_consistent() {
        let v = assess(&mat(96_000, |_| 140), &pcm(96_000, 24));
        assert_eq!(v.findings, vec![Finding::Consistent]);
        assert!(!v.sharp);
    }

    #[test]
    fn silence_has_no_cutoff() {
        let s = Spectrogram { sample_rate: 44_100, duration_s: 1.0, cols: 4, rows: 8, db: vec![0; 32], fits_16bit: false };
        let v = assess(&s, &pcm(44_100, 16));
        assert_eq!(v.cutoff_hz, None);
        assert_eq!(v.findings, vec![Finding::Consistent]);
    }
}
