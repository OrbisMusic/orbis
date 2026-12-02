use crate::BiquadCoeffs;
use orbis_types::HeadSpaceConfig;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Average adult head radius (m) and speed of sound (m/s) for the spherical-head model.
const HEAD_RADIUS_M: f64 = 0.0875;
const SPEED_OF_SOUND: f64 = 343.0;
/// Brown & Duda (1998) head-shadow minimum and the incidence angle where it occurs.
const ALPHA_MIN: f64 = 0.1;
const THETA_MIN_DEG: f64 = 150.0;
/// Early reflections: [same-side, opposite-side] arrival (ms) per ear, staggered so L/R decorrelate.
const REFL_MS: [[f64; 2]; 2] = [[3.9, 5.3], [4.6, 6.1]];
const REFL_LP_HZ: f64 = 6_000.0;
const MAX_DELAY_SECS: f64 = 0.008;

/// Physical quantities the head model derives from a config, for display and tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadModel {
    /// Interaural time difference of each speaker (µs).
    pub itd_us: f64,
    /// Far-ear / near-ear level at high frequency (dB), from the head shadow.
    pub shadow_db: f64,
    /// Brown-Duda alpha for the far (contralateral) and near (ipsilateral) ear.
    pub alpha_far: f64,
    pub alpha_near: f64,
}

impl HeadModel {
    pub fn from_config(cfg: &HeadSpaceConfig) -> Self {
        let c = cfg.sanitized();
        let az = (c.angle_deg / 2.0).to_radians();
        // Woodworth ray-traced ITD around a rigid sphere.
        let itd = HEAD_RADIUS_M / SPEED_OF_SOUND * (az + az.sin());
        let alpha = |incidence_deg: f64| (1.0 + ALPHA_MIN / 2.0) + (1.0 - ALPHA_MIN / 2.0) * (incidence_deg / THETA_MIN_DEG * PI).cos();
        // Incidence is measured from each ear's axis: the far ear sees 90° + azimuth, the near ear 90° - azimuth.
        let half = c.angle_deg / 2.0;
        let (alpha_far, alpha_near) = (alpha(90.0 + half), alpha(90.0 - half));
        Self { itd_us: itd * 1e6, shadow_db: 20.0 * (alpha_far / alpha_near).log10(), alpha_far, alpha_near }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Bq {
    c: BiquadCoeffs,
    z1: f64,
    z2: f64,
}

impl Bq {
    fn new(c: BiquadCoeffs) -> Self {
        Self { c, z1: 0.0, z2: 0.0 }
    }
    #[inline]
    fn run(&mut self, x: f64) -> f64 {
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        y
    }
    fn clear(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Linkwitz-Riley 4th-order 3-way split at 800 Hz / 4 kHz.
#[derive(Debug, Clone, Copy, Default)]
struct BandSplit {
    lo: [Bq; 2],
    hi: [Bq; 2],
    mid: [Bq; 2],
    top: [Bq; 2],
}

impl BandSplit {
    fn new(sr: f64) -> Self {
        let q = FRAC_1_SQRT_2;
        let lp1 = Bq::new(BiquadCoeffs::lowpass(HeadSpaceConfig::LOW_MID_HZ, q, sr));
        let hp1 = Bq::new(BiquadCoeffs::highpass(HeadSpaceConfig::LOW_MID_HZ, q, sr));
        let lp2 = Bq::new(BiquadCoeffs::lowpass(HeadSpaceConfig::MID_HIGH_HZ, q, sr));
        let hp2 = Bq::new(BiquadCoeffs::highpass(HeadSpaceConfig::MID_HIGH_HZ, q, sr));
        Self { lo: [lp1; 2], hi: [hp1; 2], mid: [lp2; 2], top: [hp2; 2] }
    }
    #[inline]
    fn run(&mut self, x: f64, g: [f64; 3]) -> f64 {
        let cascade = |b: &mut [Bq; 2], v: f64| {
            let t = b[0].run(v);
            b[1].run(t)
        };
        let lo = cascade(&mut self.lo, x);
        let rest = cascade(&mut self.hi, x);
        let mid = cascade(&mut self.mid, rest);
        let top = cascade(&mut self.top, rest);
        g[0] * lo + g[1] * mid + g[2] * top
    }
    fn clear(&mut self) {
        for b in self.lo.iter_mut().chain(&mut self.hi).chain(&mut self.mid).chain(&mut self.top) {
            b.clear();
        }
    }
}

/// HeadSpace: speakers-in-a-room on headphones. Each ear hears the opposite channel through a
/// spherical-head model (Woodworth ITD + Brown-Duda head shadow), with per-band trims, early room
/// reflections, and tone shelves. The direct path is never delayed, so latency is zero.
pub struct HeadSpace {
    sr: f64,
    slew: f64,
    ring: Vec<[f64; 2]>,
    mask: usize,
    w: usize,
    // Slewed scalars (current, target) so slider drags never click.
    itd: (f64, f64),
    amount: (f64, f64),
    refl: (f64, f64),
    norm: (f64, f64),
    bands: [f64; 3],
    split_active: bool,
    shadow: [f64; 3],
    shadow_state: [[f64; 2]; 2],
    split: [BandSplit; 2],
    refl_delay: [[usize; 2]; 2],
    refl_lp: f64,
    refl_state: [f64; 2],
    treble: [Bq; 2],
    bass: [Bq; 2],
}

impl HeadSpace {
    pub fn new(sample_rate: f64, cfg: &HeadSpaceConfig) -> Self {
        let sr = if sample_rate.is_finite() { sample_rate.max(8_000.0) } else { 48_000.0 };
        let len = ((MAX_DELAY_SECS * sr) as usize + 8).next_power_of_two();
        let mut me = Self {
            sr,
            slew: 1.0 - (-1.0 / (0.020 * sr)).exp(),
            ring: vec![[0.0; 2]; len],
            mask: len - 1,
            w: 0,
            itd: (1.0, 1.0),
            amount: (0.0, 0.0),
            refl: (0.0, 0.0),
            norm: (1.0, 1.0),
            bands: [1.0; 3],
            split_active: false,
            shadow: [1.0, 0.0, 0.0],
            shadow_state: [[0.0; 2]; 2],
            split: [BandSplit::new(sr); 2],
            refl_delay: REFL_MS.map(|ms| ms.map(|m| (m * 1e-3 * sr).round() as usize)),
            refl_lp: 1.0 - (-2.0 * PI * REFL_LP_HZ / sr).exp(),
            refl_state: [0.0; 2],
            treble: [Bq::default(); 2],
            bass: [Bq::default(); 2],
        };
        me.update(cfg);
        me.itd.0 = me.itd.1;
        me.amount.0 = me.amount.1;
        me.refl.0 = me.refl.1;
        me.norm.0 = me.norm.1;
        me
    }

    pub fn update(&mut self, cfg: &HeadSpaceConfig) {
        let c = cfg.sanitized();
        let m = HeadModel::from_config(&c);
        self.itd.1 = (m.itd_us * 1e-6 * self.sr).max(1.0);
        // Far/near ratio of two Brown-Duda filters sharing pole 2c/a: (α_f s + β)/(α_n s + β), bilinear.
        let beta = 2.0 * SPEED_OF_SOUND / HEAD_RADIUS_M;
        let k = 2.0 * self.sr;
        let den = m.alpha_near * k + beta;
        self.shadow = [(m.alpha_far * k + beta) / den, (beta - m.alpha_far * k) / den, (beta - m.alpha_near * k) / den];
        self.bands = [c.band_low, c.band_mid, c.band_high];
        self.split_active = (c.band_low - c.band_mid).abs() > 1e-6 || (c.band_mid - c.band_high).abs() > 1e-6;
        self.amount.1 = c.amount;
        self.refl.1 = c.reflector * 0.5;
        // Mono bass passes at unity: the crossfeed and reflections must not add level or clip.
        self.norm.1 = 1.0 / (1.0 + c.amount * c.band_low + self.refl.1);
        let tr = BiquadCoeffs::high_shelf(c.treble_hz, c.treble_db, FRAC_1_SQRT_2, self.sr);
        let ba = BiquadCoeffs::low_shelf(c.bass_hz, c.bass_db, FRAC_1_SQRT_2, self.sr);
        for ch in 0..2 {
            self.treble[ch].c = tr;
            self.bass[ch].c = ba;
        }
    }

    pub fn reset(&mut self) {
        self.ring.fill([0.0; 2]);
        self.shadow_state = [[0.0; 2]; 2];
        self.refl_state = [0.0; 2];
        for s in &mut self.split {
            s.clear();
        }
        for b in self.treble.iter_mut().chain(&mut self.bass) {
            b.clear();
        }
    }

    #[inline]
    fn tap(&self, ch: usize, delay: usize) -> f64 {
        self.ring[self.w.wrapping_sub(delay) & self.mask][ch]
    }

    /// 4-point Lagrange fractional delay (flat to well past 10 kHz at 44.1 kHz for sub-ms ITDs).
    #[inline]
    fn frac_tap(&self, ch: usize, delay: f64) -> f64 {
        let n = delay.floor() as usize;
        let d = delay - n as f64;
        let (xm1, x0, x1, x2) = (self.tap(ch, n - 1), self.tap(ch, n), self.tap(ch, n + 1), self.tap(ch, n + 2));
        let h_m1 = -d * (d - 1.0) * (d - 2.0) / 6.0;
        let h0 = (d + 1.0) * (d - 1.0) * (d - 2.0) / 2.0;
        let h1 = -(d + 1.0) * d * (d - 2.0) / 2.0;
        let h2 = (d + 1.0) * d * (d - 1.0) / 6.0;
        h_m1 * xm1 + h0 * x0 + h1 * x1 + h2 * x2
    }

    #[inline]
    pub fn process_frame(&mut self, x: [f64; 2]) -> [f64; 2] {
        self.ring[self.w] = x;
        let a = self.slew;
        for p in [&mut self.itd, &mut self.amount, &mut self.refl, &mut self.norm] {
            p.0 += a * (p.1 - p.0);
        }
        let mut y = [0.0; 2];
        for (ear, out) in y.iter_mut().enumerate() {
            let src = 1 - ear;
            let raw = self.frac_tap(src, self.itd.0);
            let st = &mut self.shadow_state[ear];
            let sh = self.shadow[0] * raw + self.shadow[1] * st[0] - self.shadow[2] * st[1];
            *st = [raw, sh];
            let cross = if self.split_active { self.split[ear].run(sh, self.bands) } else { sh * self.bands[0] };
            let [d_same, d_opp] = self.refl_delay[ear];
            let r_in = 0.5 * (self.tap(ear, d_same) + self.tap(src, d_opp));
            self.refl_state[ear] += self.refl_lp * (r_in - self.refl_state[ear]);
            let mixed = (x[ear] + self.amount.0 * cross + self.refl.0 * self.refl_state[ear]) * self.norm.0;
            *out = self.bass[ear].run(self.treble[ear].run(mixed));
        }
        self.w = (self.w + 1) & self.mask;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> HeadSpaceConfig {
        HeadSpaceConfig { reflector: 0.0, ..Default::default() }
    }

    fn steady_rms(hs: &mut HeadSpace, f: f64, sr: f64, input_l: bool) -> [f64; 2] {
        let n = (sr * 0.5) as usize;
        let mut acc = [0.0; 2];
        for i in 0..n {
            let s = (2.0 * PI * f * i as f64 / sr).sin();
            let y = hs.process_frame(if input_l { [s, 0.0] } else { [s, s] });
            if i > n / 2 {
                acc[0] += y[0] * y[0];
                acc[1] += y[1] * y[1];
            }
        }
        acc.map(|v| (v / (n / 2) as f64).sqrt())
    }

    #[test]
    fn model_matches_published_spherical_head_values() {
        let m = HeadModel::from_config(&HeadSpaceConfig { angle_deg: 60.0, ..Default::default() });
        // Woodworth at ±30°: a/c (π/6 + 1/2) ≈ 262 µs.
        assert!((m.itd_us - 262.0).abs() < 3.0, "itd {}", m.itd_us);
        assert!(m.shadow_db < -10.0 && m.shadow_db > -18.0, "shadow {}", m.shadow_db);
        let wide = HeadModel::from_config(&HeadSpaceConfig { angle_deg: 110.0, ..Default::default() });
        assert!(wide.itd_us > m.itd_us && wide.shadow_db < m.shadow_db);
    }

    #[test]
    fn mono_bass_passes_at_unity_so_crossfeed_never_adds_clipping() {
        let sr = 48_000.0;
        let c = HeadSpaceConfig { reflector: 1.0, amount: 1.0, ..Default::default() };
        let want = 1.0 / 2_f64.sqrt();
        // Every path has positive gain, so mono can only lose level away from DC (comb), never gain.
        for f in [40.0, 100.0, 300.0, 1_000.0, 3_000.0, 9_000.0] {
            let rms = steady_rms(&mut HeadSpace::new(sr, &c), f, sr, false);
            assert!(rms[0] / want < 1.01, "{f} Hz mono gained {}", rms[0] / want);
        }
        let mut hs = HeadSpace::new(sr, &c);
        let dc = (0..20_000).map(|_| hs.process_frame([0.5, 0.5])).last().unwrap();
        assert!((dc[0] - 0.5).abs() < 1e-6, "DC {}", dc[0]);
    }

    #[test]
    fn head_shadow_lets_bass_cross_but_blocks_treble() {
        let sr = 48_000.0;
        let lo = steady_rms(&mut HeadSpace::new(sr, &cfg()), 200.0, sr, true);
        let hi = steady_rms(&mut HeadSpace::new(sr, &cfg()), 10_000.0, sr, true);
        let lo_ratio = lo[1] / lo[0];
        let hi_ratio = hi[1] / hi[0];
        assert!(lo_ratio > 0.5, "bass crossfeed {lo_ratio}");
        assert!(hi_ratio < lo_ratio * 0.35, "treble {hi_ratio} vs bass {lo_ratio}");
    }

    #[test]
    fn opposite_ear_hears_the_impulse_one_itd_later() {
        let sr = 96_000.0;
        let mut hs = HeadSpace::new(sr, &HeadSpaceConfig { band_high: 1.0, ..cfg() });
        let ir: Vec<[f64; 2]> = (0..400).map(|i| hs.process_frame([if i == 0 { 1.0 } else { 0.0 }, 0.0])).collect();
        let peak = ir.iter().enumerate().max_by(|a, b| a.1[1].abs().total_cmp(&b.1[1].abs())).unwrap().0;
        let want = 262e-6 * sr;
        assert!((peak as f64 - want).abs() <= 2.0, "peak at {peak}, want ~{want:.1}");
        assert!(ir[0][0] > 0.5, "direct path must be undelayed");
    }

    #[test]
    fn band_trims_shape_only_their_band() {
        let sr = 48_000.0;
        let c = HeadSpaceConfig { band_high: 0.0, ..cfg() };
        let lo = steady_rms(&mut HeadSpace::new(sr, &c), 150.0, sr, true);
        let hi = steady_rms(&mut HeadSpace::new(sr, &c), 12_000.0, sr, true);
        assert!(lo[1] / lo[0] > 0.5);
        assert!(hi[1] / hi[0] < 0.02, "high band should be muted: {}", hi[1] / hi[0]);
    }

    #[test]
    fn stays_finite_across_rates_and_settings() {
        for sr in [44_100.0, 192_000.0, 768_000.0] {
            let mut hs =
                HeadSpace::new(sr, &HeadSpaceConfig { angle_deg: 120.0, reflector: 1.0, band_mid: 1.5, treble_db: 6.0, bass_db: -6.0, ..Default::default() });
            let mut seed = 1_u64;
            for _ in 0..20_000 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let v = (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
                let y = hs.process_frame([v, -v]);
                assert!(y[0].is_finite() && y[1].is_finite());
            }
        }
    }
}
