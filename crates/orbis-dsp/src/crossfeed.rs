use std::f64::consts::PI;

/// Bauer Stereophonic-to-Binaural (BS2B) standard reference presets (Boris Mikhaylov, MIT equations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bs2bPreset {
    #[default]
    Default,
    ChuMoy,
    JanMeier,
}

impl Bs2bPreset {
    pub fn params(self) -> (f64, f64) {
        match self {
            Self::Default => (700.0, 4.5),
            Self::ChuMoy => (700.0, 6.0),
            Self::JanMeier => (650.0, 9.5),
        }
    }
}

/// Clean-room 64-bit `f64` BS2B crossfeed: high-boost direct path + low-pass cross-channel path.
#[derive(Debug, Clone)]
pub struct Bs2bCrossfeed {
    a0_lo: f64,
    b1_lo: f64,
    a0_hi: f64,
    a1_hi: f64,
    b1_hi: f64,
    gain: f64,
    lo_state: [f64; 2],
    hi_state: [f64; 2],
    hi_prev_in: [f64; 2],
}

impl Bs2bCrossfeed {
    pub fn new(sample_rate: f64, preset: Bs2bPreset) -> Self {
        let (fcut, feed_db) = preset.params();
        Self::from_params(sample_rate, fcut, feed_db)
    }

    pub fn from_params(sample_rate: f64, fcut_hz: f64, feed_db: f64) -> Self {
        let sr = sample_rate.max(8_000.0);
        let fcut = fcut_hz.clamp(300.0, 2_000.0);
        let feed = feed_db.clamp(1.0, 15.0);
        // libbs2b reference formulas (feed in dB): direct path keeps more DC than the cross path.
        let gb_lo = feed * -5.0 / 6.0 - 3.0;
        let gb_hi = feed / 6.0 - 3.0;
        let g_lo = 10.0_f64.powf(gb_lo / 20.0);
        let g_hi = 1.0 - 10.0_f64.powf(gb_hi / 20.0);

        let fc_lo = fcut;
        let fc_hi = fc_lo * 2.0_f64.powf((gb_lo - 20.0 * g_hi.log10()) / 12.0);
        let x_lo = (-2.0 * PI * fc_lo / sr).exp();
        let x_hi = (-2.0 * PI * fc_hi / sr).exp();

        let b1_lo = x_lo;
        let a0_lo = g_lo * (1.0 - x_lo);

        let b1_hi = x_hi;
        let a0_hi = 1.0 - g_hi * (1.0 - x_hi);
        let a1_hi = -x_hi;

        let gain = 1.0 / (1.0 - g_hi + g_lo);
        Self {
            a0_lo,
            b1_lo,
            a0_hi,
            a1_hi,
            b1_hi,
            gain,
            lo_state: [0.0; 2],
            hi_state: [0.0; 2],
            hi_prev_in: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.lo_state = [0.0; 2];
        self.hi_state = [0.0; 2];
        self.hi_prev_in = [0.0; 2];
    }

    #[inline]
    pub fn process_frame(&mut self, x: [f64; 2]) -> [f64; 2] {
        let mut hi = [0.0; 2];
        let mut lo = [0.0; 2];
        for ch in 0..2 {
            hi[ch] = self.a0_hi * x[ch] + self.a1_hi * self.hi_prev_in[ch] + self.b1_hi * self.hi_state[ch];
            self.hi_prev_in[ch] = x[ch];
            self.hi_state[ch] = hi[ch];

            lo[ch] = self.a0_lo * x[ch] + self.b1_lo * self.lo_state[ch];
            self.lo_state[ch] = lo[ch];
        }
        [(hi[0] + lo[1]) * self.gain, (hi[1] + lo[0]) * self.gain]
    }
}

#[cfg(test)]
mod tests {
    use super::{Bs2bCrossfeed, Bs2bPreset};
    use std::f64::consts::PI;

    #[test]
    fn hard_left_bass_stays_left() {
        for preset in [Bs2bPreset::Default, Bs2bPreset::ChuMoy, Bs2bPreset::JanMeier] {
            let mut bs2b = Bs2bCrossfeed::new(48_000.0, preset);
            let (mut el, mut er) = (0.0, 0.0);
            for i in 0..48_000 {
                let y = bs2b.process_frame([(2.0 * PI * 100.0 * i as f64 / 48_000.0).sin() * 0.5, 0.0]);
                if i > 4_800 { el += y[0] * y[0]; er += y[1] * y[1]; }
            }
            assert!(el > er && er > 0.0, "{preset:?}: left {el} must exceed right {er}");
        }
    }
}
