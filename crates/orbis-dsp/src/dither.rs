/// Decorrelated PRNG 2-LSB Triangular PDF (TPDF) dither at 24-bit quantization (Vanderkooy & Lipshitz, 1984).
#[derive(Debug, Clone)]
pub struct TpdfDither24 {
    state: u64,
}

impl Default for TpdfDither24 {
    fn default() -> Self {
        Self { state: 0x9E37_79B9_7F4A_7C15 }
    }
}

impl TpdfDither24 {
    #[inline]
    pub fn next_sample(&mut self) -> f64 {
        let mut step = || {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            (self.state as f64 / u64::MAX as f64) - 0.5
        };
        (step() + step()) * (1.0 / 8_388_608.0)
    }
}

use orbis_types::{DitherConfig, NoiseShaping};

/// Wannamaker 9-tap F-weighted error-feedback filter (44.1 kHz design): NTF = 1 - Σ h z^-k notches
/// ~-24 dB around 3.5 kHz where hearing is most sensitive and moves the noise above 15 kHz.
const F_WEIGHTED_9: [f64; 9] = [2.412, -3.370, 3.937, -4.174, 3.353, -2.205, 1.281, -0.569, 0.0847];
/// 1st-order high-pass NTF (1 - z^-1): safe at any rate.
const LIGHT_1: [f64; 1] = [1.0];

/// Word-length reduction done properly: TPDF dither + optional noise shaping, quantising every sample
/// onto the target integer grid so the DAC's own conversion is exact (no hidden truncation).
#[derive(Debug, Clone)]
pub struct Requantizer {
    lsb: f64,
    coeffs: &'static [f64],
    err: [[f64; 9]; 2],
    rng: u64,
}

impl Requantizer {
    pub fn new(cfg: DitherConfig, sample_rate: f64) -> Self {
        let coeffs: &'static [f64] = match cfg.shaping {
            NoiseShaping::Off => &[],
            NoiseShaping::Light => &LIGHT_1,
            // The psychoacoustic curve is tuned for 44.1/48 kHz; at high rates the notch would land in
            // the wrong place, and there is ultrasonic room anyway, so fall back to the gentle shaper.
            NoiseShaping::Psychoacoustic if sample_rate <= 50_000.0 => &F_WEIGHTED_9,
            NoiseShaping::Psychoacoustic => &LIGHT_1,
        };
        Self { lsb: (2.0_f64).powi(1 - cfg.bits.bits() as i32), coeffs, err: [[0.0; 9]; 2], rng: 0x9E37_79B9_7F4A_7C15 }
    }

    /// The shaper actually in use (differs from the request when Psychoacoustic falls back at high rates).
    pub fn effective_shaping(&self) -> NoiseShaping {
        match self.coeffs.len() { 0 => NoiseShaping::Off, 1 => NoiseShaping::Light, _ => NoiseShaping::Psychoacoustic }
    }

    pub fn reset(&mut self) { self.err = [[0.0; 9]; 2]; }

    #[inline]
    fn uniform(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 * (1.0 / (1u64 << 53) as f64) - 0.5
    }

    #[inline]
    pub fn process(&mut self, x: f64, ch: usize) -> f64 {
        let e = &self.err[ch];
        let fb: f64 = self.coeffs.iter().zip(e).map(|(c, e)| c * e).sum();
        let v = x - fb;
        let tpdf = self.uniform() + self.uniform();
        let y = ((v / self.lsb) + tpdf).round() * self.lsb;
        // Bound the fed-back error so a clipped burst cannot make the high-order loop run away.
        let err = (y - v).clamp(-4.0 * self.lsb, 4.0 * self.lsb);
        let e = &mut self.err[ch];
        e.copy_within(0..8, 1);
        e[0] = err;
        y.clamp(-1.0, 1.0 - self.lsb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbis_types::DitherBits;
    use std::f64::consts::PI;

    fn band_power(e: &[f64], f_lo: f64, f_hi: f64, sr: f64) -> f64 {
        // Goertzel over a sweep of bins in the band.
        let n = e.len() as f64;
        let mut p = 0.0;
        let mut f = f_lo;
        while f <= f_hi {
            let w = 2.0 * PI * f / sr;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in e.iter().enumerate() { re += v * (w * i as f64).cos(); im -= v * (w * i as f64).sin(); }
            p += (re * re + im * im) / n;
            f += 250.0;
        }
        p
    }

    fn error_signal(shaping: NoiseShaping) -> Vec<f64> {
        let mut q = Requantizer::new(DitherConfig { bits: DitherBits::Bits16, shaping }, 44_100.0);
        (0..16_384).map(|i| {
            let x = 0.25 * (2.0 * PI * 997.0 * i as f64 / 44_100.0).sin();
            q.process(x, 0) - x
        }).collect()
    }

    #[test]
    fn output_sits_exactly_on_the_16_bit_grid() {
        let mut q = Requantizer::new(DitherConfig { bits: DitherBits::Bits16, shaping: NoiseShaping::Psychoacoustic }, 44_100.0);
        for i in 0..10_000 {
            let y = q.process(0.3 * (i as f64 * 0.01).sin(), 0);
            let k = y * 32_768.0;
            assert!((k - k.round()).abs() < 1e-9, "off-grid {y}");
        }
    }

    #[test]
    fn psychoacoustic_shaping_lowers_noise_where_hearing_is_most_sensitive() {
        let flat = band_power(&error_signal(NoiseShaping::Off), 2_000.0, 5_000.0, 44_100.0);
        let shaped = band_power(&error_signal(NoiseShaping::Psychoacoustic), 2_000.0, 5_000.0, 44_100.0);
        let gain_db = 10.0 * (shaped / flat).log10();
        assert!(gain_db < -12.0, "2-5 kHz noise only moved {gain_db:.1} dB");
        let light = band_power(&error_signal(NoiseShaping::Light), 200.0, 2_000.0, 44_100.0);
        let flat_lo = band_power(&error_signal(NoiseShaping::Off), 200.0, 2_000.0, 44_100.0);
        assert!(light < flat_lo, "light shaper should lower LF noise");
    }

    #[test]
    fn high_rate_falls_back_to_light_shaping() {
        let q = Requantizer::new(DitherConfig { bits: DitherBits::Bits24, shaping: NoiseShaping::Psychoacoustic }, 96_000.0);
        assert_eq!(q.effective_shaping(), NoiseShaping::Light);
    }

    #[test]
    fn full_scale_square_stays_bounded() {
        let mut q = Requantizer::new(DitherConfig { bits: DitherBits::Bits16, shaping: NoiseShaping::Psychoacoustic }, 44_100.0);
        for i in 0..50_000 {
            let y = q.process(if (i / 50) % 2 == 0 { 1.2 } else { -1.2 }, 0);
            assert!(y.is_finite() && y.abs() <= 1.0);
        }
    }
}
