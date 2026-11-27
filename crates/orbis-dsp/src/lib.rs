use orbis_types::{DspConfig, PeqBand};
use std::f64::consts::PI;
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
struct BiquadCoeffs {
    b0: f64, b1: f64, b2: f64, a1: f64, a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 }
    }
}

impl BiquadCoeffs {
    /// Robert Bristow-Johnson Audio-EQ-Cookbook peaking EQ in 64-bit IEEE-754.
    fn peaking(band: PeqBand, sample_rate: f64) -> Self {
        let band = band.clamped();
        if !band.enabled || band.gain_db.abs() < 1e-6 {
            return Self::default();
        }
        let a = 10.0_f64.powf(band.gain_db / 40.0);
        let w0 = 2.0 * PI * band.freq_hz.min(sample_rate * 0.48) / sample_rate;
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

    #[inline]
    fn is_identity(&self) -> bool {
        (self.b0 - 1.0).abs() < 1e-9 && self.b1.abs() < 1e-9 && self.b2.abs() < 1e-9
            && self.a1.abs() < 1e-9 && self.a2.abs() < 1e-9
    }

    #[inline]
    fn slew_towards(&mut self, t: &Self, alpha: f64) {
        self.b0 += alpha * (t.b0 - self.b0);
        self.b1 += alpha * (t.b1 - self.b1);
        self.b2 += alpha * (t.b2 - self.b2);
        self.a1 += alpha * (t.a1 - self.a1);
        self.a2 += alpha * (t.a2 - self.a2);
    }
}

#[derive(Debug, Clone, Default)]
struct SlewedSection {
    cur: BiquadCoeffs,
    target: BiquadCoeffs,
    z1: [f64; 2],
    z2: [f64; 2],
}

impl SlewedSection {
    #[inline]
    fn is_settled_identity(&self) -> bool {
        self.cur.is_identity() && self.target.is_identity()
    }
}

pub struct DspProcessor {
    sample_rate: f64,
    slew_alpha: f64,
    cf_alpha: f64,
    cur_gain: f64,
    target_gain: f64,
    sections: Vec<SlewedSection>,
    crossfeed: bool,
    cf_low: [f64; 2],
    dither_24bit: bool,
    rng_state: u64,
    pub clipped_samples: u64,
    pub last_headroom_x: f32,
    pub peak_lr: [f32; 2],
}

impl DspProcessor {
    pub fn new(sample_rate: u32, cfg: &DspConfig, initial_volume: f64) -> Self {
        let sr = f64::from(sample_rate.max(8_000));
        // 10ms exponential slewing constant prevents zipper clicks during 120Hz UI edits.
        let slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let cf_alpha = 1.0 - (-2.0 * PI * 700.0 / sr).exp();
        let section_count = cfg.bands.len().max(8);
        let mut proc = Self {
            sample_rate: sr,
            slew_alpha,
            cf_alpha,
            cur_gain: 1.0,
            target_gain: 1.0,
            sections: vec![SlewedSection::default(); section_count],
            crossfeed: false,
            cf_low: [0.0; 2],
            dither_24bit: false,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            clipped_samples: 0,
            last_headroom_x: 120.0,
            peak_lr: [0.0; 2],
        };
        proc.update_config(cfg, initial_volume);
        proc.cur_gain = proc.target_gain;
        for sec in &mut proc.sections {
            sec.cur = sec.target;
        }
        proc
    }

    pub fn reset_stream_state(&mut self) {
        for sec in &mut self.sections {
            sec.z1 = [0.0; 2];
            sec.z2 = [0.0; 2];
        }
        self.cf_low = [0.0; 2];
        self.clipped_samples = 0;
        self.peak_lr = [0.0; 2];
    }

    pub fn update_config(&mut self, cfg: &DspConfig, linear_volume: f64) {
        let preamp_db = if cfg.preamp_db.is_finite() { cfg.preamp_db } else { 0.0 };
        let vol = if linear_volume.is_finite() { linear_volume } else { 0.0 };
        let preamp_lin = 10.0_f64.powf(preamp_db.clamp(-24.0, 12.0) / 20.0);
        self.target_gain = (preamp_lin * vol.clamp(0.0, 1.0)).clamp(0.0, 4.0);
        self.crossfeed = cfg.crossfeed_enabled;
        self.dither_24bit = cfg.dither_24bit;
        if cfg.bands.len() > self.sections.len() {
            self.sections.resize(cfg.bands.len(), SlewedSection::default());
        }
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.target = cfg
                .bands
                .get(i)
                .copied()
                .map(|b| BiquadCoeffs::peaking(b, self.sample_rate))
                .unwrap_or_default();
        }
    }

    #[inline]
    fn next_tpdf_24bit(&mut self) -> f64 {
        let mut step = || {
            self.rng_state ^= self.rng_state << 13;
            self.rng_state ^= self.rng_state >> 7;
            self.rng_state ^= self.rng_state << 17;
            (self.rng_state as f64 / u64::MAX as f64) - 0.5
        };
        let lsb_24 = 1.0 / 8_388_608.0;
        (step() + step()) * lsb_24
    }

    fn is_unity_bypass(&self) -> bool {
        !self.crossfeed
            && !self.dither_24bit
            && (self.cur_gain - 1.0).abs() < 1e-9
            && (self.target_gain - 1.0).abs() < 1e-9
            && self.sections.iter().all(SlewedSection::is_settled_identity)
    }

    pub fn process_stereo_f32(&mut self, interleaved: &mut [f32]) {
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        let mut peak_l = 0.0_f32;
        let mut peak_r = 0.0_f32;

        if self.is_unity_bypass() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                for slot in frame.iter_mut() {
                    let s = if slot.is_finite() { *slot } else { 0.0 };
                    *slot = if s.abs() > 1.0 {
                        self.clipped_samples = self.clipped_samples.saturating_add(1);
                        s.clamp(-1.0, 1.0)
                    } else {
                        s
                    };
                }
                peak_l = peak_l.max(frame[0].abs());
                peak_r = peak_r.max(frame[1].abs());
            }
        } else {
            let cf_alpha = self.cf_alpha;
            for frame in interleaved.as_chunks_mut::<2>().0 {
                self.cur_gain += self.slew_alpha * (self.target_gain - self.cur_gain);
                let mut x = [
                    if frame[0].is_finite() { f64::from(frame[0]) * self.cur_gain } else { 0.0 },
                    if frame[1].is_finite() { f64::from(frame[1]) * self.cur_gain } else { 0.0 },
                ];

                for sec in &mut self.sections {
                    if sec.is_settled_identity() {
                        continue;
                    }
                    sec.cur.slew_towards(&sec.target, self.slew_alpha);
                    for ch in 0..2 {
                        let y = sec.cur.b0 * x[ch] + sec.z1[ch];
                        let z1 = sec.cur.b1 * x[ch] - sec.cur.a1 * y + sec.z2[ch];
                        let z2 = sec.cur.b2 * x[ch] - sec.cur.a2 * y;
                        if y.is_finite() && z1.is_finite() && z2.is_finite() {
                            sec.z1[ch] = z1;
                            sec.z2[ch] = z2;
                            x[ch] = y;
                        } else {
                            sec.z1[ch] = 0.0;
                            sec.z2[ch] = 0.0;
                            x[ch] = 0.0;
                        }
                    }
                }

                if self.crossfeed {
                    self.cf_low[0] += cf_alpha * (x[0] - self.cf_low[0]);
                    self.cf_low[1] += cf_alpha * (x[1] - self.cf_low[1]);
                    let (l, r) = (x[0] * 0.86 + self.cf_low[1] * 0.22, x[1] * 0.86 + self.cf_low[0] * 0.22);
                    x = [l, r];
                }

                for ch in 0..2 {
                    if self.dither_24bit {
                        x[ch] += self.next_tpdf_24bit();
                    }
                    if !x[ch].is_finite() {
                        x[ch] = 0.0;
                    } else if x[ch].abs() > 1.0 {
                        self.clipped_samples = self.clipped_samples.saturating_add(1);
                        x[ch] = x[ch].clamp(-1.0, 1.0);
                    }
                    frame[ch] = x[ch] as f32;
                }
                peak_l = peak_l.max(frame[0].abs());
                peak_r = peak_r.max(frame[1].abs());
            }
        }

        self.peak_lr = [peak_l, peak_r];
        let frames = (interleaved.len() / 2) as f64;
        let audio_secs = frames / self.sample_rate;
        let elapsed = started.elapsed().as_secs_f64().max(1e-7);
        self.last_headroom_x = (audio_secs / elapsed).clamp(1.0, 999.0) as f32;
    }
}
