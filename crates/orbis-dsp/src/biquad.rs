use orbis_types::{DspConfig, MAX_PEQ_BANDS, PeqBand, PeqFilterKind};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 }
    }
}

impl BiquadCoeffs {
    /// Dispatches Peaking, Low-Shelf, or High-Shelf 64-bit RBJ filter coefficients for `band`.
    pub fn from_band(band: PeqBand, sample_rate: f64) -> Self {
        let band = band.clamped();
        if !band.enabled || band.gain_db.abs() < 1e-6 {
            return Self::default();
        }
        match band.kind {
            PeqFilterKind::Peak => Self::peaking(band, sample_rate),
            PeqFilterKind::LowShelf => Self::low_shelf(band.freq_hz, band.gain_db, band.q, sample_rate),
            PeqFilterKind::HighShelf => Self::high_shelf(band.freq_hz, band.gain_db, band.q, sample_rate),
        }
    }

    /// Robert Bristow-Johnson Audio-EQ-Cookbook peaking EQ in 64-bit IEEE-754.
    pub fn peaking(band: PeqBand, sample_rate: f64) -> Self {
        let band = band.clamped();
        let sr = if sample_rate.is_finite() { sample_rate.max(8_000.0) } else { 48_000.0 };
        if !band.enabled || band.gain_db.abs() < 1e-6 {
            return Self::default();
        }
        let a = 10.0_f64.powf(band.gain_db / 40.0);
        let w0 = 2.0 * PI * band.freq_hz.min(sr * 0.48) / sr;
        let alpha = w0.sin() / (2.0 * band.q);
        let cos_w0 = w0.cos();
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }

    /// RBJ 2nd-order low-pass (`q` = 1/√2 → Butterworth; two in cascade = Linkwitz-Riley 4).
    pub fn lowpass(freq_hz: f64, q: f64, sample_rate: f64) -> Self {
        let w0 = 2.0 * PI * freq_hz.clamp(10.0, sample_rate * 0.49) / sample_rate;
        let (cos_w0, alpha) = (w0.cos(), w0.sin() / (2.0 * q));
        let a0 = 1.0 + alpha;
        Self { b0: (1.0 - cos_w0) / 2.0 / a0, b1: (1.0 - cos_w0) / a0, b2: (1.0 - cos_w0) / 2.0 / a0, a1: -2.0 * cos_w0 / a0, a2: (1.0 - alpha) / a0 }
    }

    /// RBJ 2nd-order high-pass, complement of [`Self::lowpass`].
    pub fn highpass(freq_hz: f64, q: f64, sample_rate: f64) -> Self {
        let w0 = 2.0 * PI * freq_hz.clamp(10.0, sample_rate * 0.49) / sample_rate;
        let (cos_w0, alpha) = (w0.cos(), w0.sin() / (2.0 * q));
        let a0 = 1.0 + alpha;
        Self { b0: (1.0 + cos_w0) / 2.0 / a0, b1: -(1.0 + cos_w0) / a0, b2: (1.0 + cos_w0) / 2.0 / a0, a1: -2.0 * cos_w0 / a0, a2: (1.0 - alpha) / a0 }
    }

    pub fn low_shelf(freq_hz: f64, gain_db: f64, q: f64, sample_rate: f64) -> Self {
        if !gain_db.is_finite() || gain_db.abs() < 1e-6 {
            return Self::default();
        }
        let sr = if sample_rate.is_finite() { sample_rate.max(8_000.0) } else { 48_000.0 };
        let f = if freq_hz.is_finite() { freq_hz } else { 100.0 };
        let qv = if q.is_finite() { q } else { 0.707 };
        let a = 10.0_f64.powf(gain_db.clamp(-15.0, 15.0) / 40.0);
        let w0 = 2.0 * PI * f.clamp(20.0, sr * 0.48) / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * qv.clamp(0.1, 18.0));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        Self {
            b0: (a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        }
    }

    pub fn high_shelf(freq_hz: f64, gain_db: f64, q: f64, sample_rate: f64) -> Self {
        if !gain_db.is_finite() || gain_db.abs() < 1e-6 {
            return Self::default();
        }
        let sr = if sample_rate.is_finite() { sample_rate.max(8_000.0) } else { 48_000.0 };
        let f = if freq_hz.is_finite() { freq_hz } else { 8_000.0 };
        let qv = if q.is_finite() { q } else { 0.707 };
        let a = 10.0_f64.powf(gain_db.clamp(-15.0, 15.0) / 40.0);
        let w0 = 2.0 * PI * f.clamp(20.0, sr * 0.48) / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * qv.clamp(0.1, 18.0));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        Self {
            b0: (a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            b1: (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            a1: (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        }
    }

    #[inline]
    pub fn is_identity(&self) -> bool {
        (self.b0 - 1.0).abs() < 1e-9
            && self.b1.abs() < 1e-9
            && self.b2.abs() < 1e-9
            && self.a1.abs() < 1e-9
            && self.a2.abs() < 1e-9
    }

    #[inline]
    pub fn slew_towards(&mut self, t: &Self, alpha: f64) {
        self.b0 += alpha * (t.b0 - self.b0);
        self.b1 += alpha * (t.b1 - self.b1);
        self.b2 += alpha * (t.b2 - self.b2);
        self.a1 += alpha * (t.a1 - self.a1);
        self.a2 += alpha * (t.a2 - self.a2);
    }

    /// Evaluates magnitude response |H(e^jw)| in dB at `freq_hz`.
    pub fn magnitude_db(&self, freq_hz: f64, sample_rate: f64) -> f64 {
        let w = 2.0 * PI * freq_hz / sample_rate;
        let (cw, sw) = (w.cos(), w.sin());
        let (c2w, s2w) = ((2.0 * w).cos(), (2.0 * w).sin());
        let num_re = self.b0 + self.b1 * cw + self.b2 * c2w;
        let num_im = -(self.b1 * sw + self.b2 * s2w);
        let den_re = 1.0 + self.a1 * cw + self.a2 * c2w;
        let den_im = -(self.a1 * sw + self.a2 * s2w);
        let mag2 = (num_re * num_re + num_im * num_im) / (den_re * den_re + den_im * den_im).max(1e-24);
        10.0 * mag2.max(1e-24).log10()
    }
}

#[derive(Debug, Clone, Default)]
pub struct SlewedSection {
    pub cur: BiquadCoeffs,
    pub target: BiquadCoeffs,
    pub z1: [f64; 2],
    pub z2: [f64; 2],
    /// `cur` has reached `target`: no more per-sample slewing. Cleared whenever `target` changes.
    pub settled: bool,
    /// Settled on identity coefficients: the section is skipped entirely.
    pub bypass: bool,
}

impl SlewedSection {
    pub fn set_target(&mut self, target: BiquadCoeffs) {
        self.target = target;
        self.settled = false;
        self.bypass = false;
    }

    /// One per-sample slew step; snaps to `target` once within 1e-9 so later samples skip the work.
    #[inline]
    pub fn slew(&mut self, alpha: f64) {
        if self.settled { return; }
        self.cur.slew_towards(&self.target, alpha);
        let (c, t) = (&self.cur, &self.target);
        let near = [c.b0 - t.b0, c.b1 - t.b1, c.b2 - t.b2, c.a1 - t.a1, c.a2 - t.a2].iter().all(|d| d.abs() < 1e-9);
        if near {
            self.cur = self.target;
            self.settled = true;
            self.bypass = self.target.is_identity();
        }
    }

    #[inline]
    pub fn is_settled_identity(&self) -> bool {
        self.cur.is_identity() && self.target.is_identity()
    }
}

/// Computes log-spaced (freq_hz, gain_db) points from 20 Hz to 20 kHz for UI EQ graphs.
pub fn magnitude_response_curve(bands: &[PeqBand], sample_rate: u32, points: usize) -> Vec<(f32, f32)> {
    let n = points.max(2);
    let sr = f64::from(sample_rate.max(8_000));
    let coeffs: Vec<BiquadCoeffs> = bands.iter().copied().map(|b| BiquadCoeffs::from_band(b, sr)).collect();
    let f_min = 20.0_f64;
    let f_max = (sr * 0.48).min(20_000.0);
    let log_ratio = (f_max / f_min).ln();
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            let freq = f_min * (t * log_ratio).exp();
            let db: f64 = coeffs.iter().map(|c| c.magnitude_db(freq, sr)).sum();
            (freq as f32, db as f32)
        })
        .collect()
}

/// Parses standard AutoEQ / EqualizerAPO ParametricEQ text into a safe `DspConfig`.
pub fn parse_autoeq_parametric(name: impl Into<String>, text: &str) -> DspConfig {
    let mut preamp_db = 0.0_f64;
    let mut bands = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Preamp:") {
            if let Some(tok) = rest.split_whitespace().next()
                && let Ok(val) = tok.parse::<f64>()
                && val.is_finite()
            {
                preamp_db = val.clamp(-24.0, 12.0);
            }
            continue;
        }
        if !trimmed.starts_with("Filter") || bands.len() >= MAX_PEQ_BANDS {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let enabled = tokens.iter().any(|t| t.eq_ignore_ascii_case("ON"));
        let kind = if tokens.iter().any(|t| matches!(t.to_ascii_uppercase().as_str(), "LS" | "LSC" | "LSQ")) {
            PeqFilterKind::LowShelf
        } else if tokens.iter().any(|t| matches!(t.to_ascii_uppercase().as_str(), "HS" | "HSC" | "HSQ")) {
            PeqFilterKind::HighShelf
        } else {
            PeqFilterKind::Peak
        };
        let mut freq_hz = None;
        let mut gain_db = None;
        let mut q = None;
        for w in tokens.windows(2) {
            match w[0] {
                "Fc" => freq_hz = w[1].parse::<f64>().ok(),
                "Gain" => gain_db = w[1].parse::<f64>().ok(),
                "Q" => q = w[1].parse::<f64>().ok(),
                _ => {}
            }
        }
        if let (Some(f), Some(g), Some(qv)) = (freq_hz, gain_db, q) {
            bands.push(PeqBand { freq_hz: f, gain_db: g, q: qv, enabled, kind }.clamped());
        }
    }
    DspConfig {
        preamp_db,
        bands,
        crossfeed_enabled: false,
        dither_24bit: true,
        preset_name: name.into(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "biquad_tests.rs"]
mod tests;
