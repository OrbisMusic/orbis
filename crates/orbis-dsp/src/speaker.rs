use orbis_types::SpeakerSetupConfig;

const MAX_DELAY_SAMPLES: usize = 20_480; // > 50 ms @ 384 kHz

/// 64-bit IEEE-754 per-channel Speaker Setup processor (slewed L/R trim, fractional acoustic delay, polarity invert, L/R swap).
pub struct SpeakerSetupProcessor {
    sample_rate: f64,
    slew_alpha: f64,
    cur_gain: [f64; 2],
    target_gain: [f64; 2],
    delay_samples: [f64; 2],
    invert: [f64; 2],
    swap_lr: bool,
    ring_l: Vec<f64>,
    ring_r: Vec<f64>,
    write_pos: usize,
    cfg: SpeakerSetupConfig,
}

impl SpeakerSetupProcessor {
    pub fn new(sample_rate: u32, cfg: SpeakerSetupConfig) -> Self {
        let sr = f64::from(sample_rate.max(8_000));
        let slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let buf_len = delay_buf_len(sr);
        let mut me = Self {
            sample_rate: sr,
            slew_alpha,
            cur_gain: [1.0, 1.0],
            target_gain: [1.0, 1.0],
            delay_samples: [0.0, 0.0],
            invert: [1.0, 1.0],
            swap_lr: false,
            ring_l: vec![0.0; buf_len],
            ring_r: vec![0.0; buf_len],
            write_pos: 0,
            cfg: SpeakerSetupConfig::default(),
        };
        me.update(cfg);
        me.cur_gain = me.target_gain;
        me
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = f64::from(sample_rate.max(8_000));
        self.sample_rate = sr;
        self.slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let buf_len = delay_buf_len(sr);
        self.ring_l = vec![0.0; buf_len];
        self.ring_r = vec![0.0; buf_len];
        self.write_pos = 0;
        self.update(self.cfg);
    }

    pub fn update(&mut self, cfg: SpeakerSetupConfig) {
        let c = cfg.sanitized();
        self.cfg = c;
        self.target_gain = [10.0_f64.powf(c.trim_l_db / 20.0), 10.0_f64.powf(c.trim_r_db / 20.0)];
        let max_d = (self.ring_l.len().saturating_sub(2)) as f64;
        self.delay_samples = [
            ((c.delay_l_ms / 1000.0) * self.sample_rate).clamp(0.0, max_d),
            ((c.delay_r_ms / 1000.0) * self.sample_rate).clamp(0.0, max_d),
        ];
        self.invert = [if c.invert_l { -1.0 } else { 1.0 }, if c.invert_r { -1.0 } else { 1.0 }];
        self.swap_lr = c.swap_lr;
    }

    pub fn reset(&mut self) {
        self.ring_l.fill(0.0);
        self.ring_r.fill(0.0);
        self.write_pos = 0;
    }

    pub fn is_settled_identity(&self) -> bool {
        self.cfg.is_identity()
            && (self.cur_gain[0] - 1.0).abs() < 1e-9
            && (self.cur_gain[1] - 1.0).abs() < 1e-9
    }

    #[inline]
    pub fn process_frame(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        if self.swap_lr {
            x.swap(0, 1);
        }
        let len = self.ring_l.len();
        self.ring_l[self.write_pos] = x[0];
        self.ring_r[self.write_pos] = x[1];

        let dl = read_fractional(&self.ring_l, self.write_pos, self.delay_samples[0]);
        let dr = read_fractional(&self.ring_r, self.write_pos, self.delay_samples[1]);
        self.write_pos = (self.write_pos + 1) % len;

        self.cur_gain[0] += self.slew_alpha * (self.target_gain[0] - self.cur_gain[0]);
        self.cur_gain[1] += self.slew_alpha * (self.target_gain[1] - self.cur_gain[1]);
        [dl * self.cur_gain[0] * self.invert[0], dr * self.cur_gain[1] * self.invert[1]]
    }
}

fn delay_buf_len(sr: f64) -> usize {
    (((SpeakerSetupConfig::MAX_DELAY_MS / 1000.0) * sr).ceil() as usize + 4).clamp(64, MAX_DELAY_SAMPLES)
}

#[inline]
fn read_fractional(ring: &[f64], write_pos: usize, delay: f64) -> f64 {
    if delay < 1e-6 {
        return ring[write_pos];
    }
    let len = ring.len();
    let d_int = delay.floor() as usize;
    let frac = delay - d_int as f64;
    let i0 = (write_pos + len - (d_int % len)) % len;
    let i1 = (i0 + len - 1) % len;
    ring[i0] + (ring[i1] - ring[i0]) * frac
}

#[cfg(test)]
mod tests {
    use super::SpeakerSetupProcessor;
    use orbis_types::SpeakerSetupConfig;

    #[test]
    fn speaker_setup_applies_exact_delay_trim_polarity_and_swap() {
        let cfg = SpeakerSetupConfig {
            trim_l_db: -6.0,
            trim_r_db: 0.0,
            delay_l_ms: 0.0,
            delay_r_ms: 1.0, // 48 samples @ 48 kHz
            invert_l: true,
            invert_r: false,
            swap_lr: false,
        };
        let mut proc = SpeakerSetupProcessor::new(48_000, cfg);
        let first = proc.process_frame([1.0, 1.0]);
        assert!((first[0] - (-0.5012)).abs() < 0.01, "expected -6 dB inverted left, got {}", first[0]);
        assert!(first[1].abs() < 1e-6, "right impulse should be delayed by 48 samples");

        let mut hit_idx = None;
        for i in 1..60 {
            let y = proc.process_frame([0.0, 0.0]);
            if y[1] > 0.9 {
                hit_idx = Some(i);
                break;
            }
        }
        assert_eq!(hit_idx, Some(48), "1.0 ms @ 48 kHz must delay exactly 48 samples");

        let mut swap = SpeakerSetupProcessor::new(48_000, SpeakerSetupConfig { swap_lr: true, ..Default::default() });
        assert_eq!(swap.process_frame([0.25, -0.75]), [-0.75, 0.25]);
    }
}
