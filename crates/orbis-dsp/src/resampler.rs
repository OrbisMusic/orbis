use std::f64::consts::PI;

const TAPS: usize = 32;
const HALF_TAPS: usize = TAPS / 2;
const PHASES: usize = 64;

/// 64-bit Kaiser-windowed polyphase sinc resampler (linear-phase FIR, strong stopband attenuation).
pub struct SincResampler {
    src_rate: u32,
    out_rate: u32,
    ratio: f64,
    phase_pos: f64,
    /// `PHASES + 1` rows: the last row is frac = 1.0 so every phase can blend rows `p` and `p + 1`.
    table: [[f64; TAPS]; PHASES + 1],
    history: [[f64; 2]; TAPS * 2],
    hist_len: usize,
}

impl SincResampler {
    pub fn new(src_rate: u32, out_rate: u32) -> Self {
        let sr = src_rate.clamp(8_000, 768_000);
        let or = out_rate.clamp(8_000, 768_000);
        let ratio = f64::from(sr) / f64::from(or);
        let cutoff = if sr > or { 0.45 * f64::from(or) / f64::from(sr) } else { 0.48 };
        let mut table = [[0.0_f64; TAPS]; PHASES + 1];
        let beta = 6.5_f64;
        let i0_beta = bessel_i0(beta);
        for (p, row) in table.iter_mut().enumerate() {
            let frac = p as f64 / PHASES as f64;
            let mut sum = 0.0_f64;
            for (k, slot) in row.iter_mut().enumerate() {
                let x = (k as f64 - (HALF_TAPS as f64 - 1.0)) - frac;
                let w_arg = (x / HALF_TAPS as f64).clamp(-1.0, 1.0);
                let win = bessel_i0(beta * (1.0 - w_arg * w_arg).max(0.0).sqrt()) / i0_beta;
                let s = if x.abs() < 1e-12 {
                    2.0 * cutoff
                } else {
                    (2.0 * PI * cutoff * x).sin() / (PI * x)
                };
                *slot = s * win;
                sum += *slot;
            }
            if sum.abs() > 1e-12 {
                for slot in row.iter_mut() {
                    *slot /= sum;
                }
            }
        }
        Self {
            src_rate: sr,
            out_rate: or,
            ratio,
            phase_pos: 0.0,
            table,
            history: [[0.0; 2]; TAPS * 2],
            hist_len: HALF_TAPS,
        }
    }

    pub fn is_passthrough(&self) -> bool {
        self.src_rate == self.out_rate
    }

    pub fn reset(&mut self) {
        self.phase_pos = 0.0;
        self.history = [[0.0; 2]; TAPS * 2];
        self.hist_len = HALF_TAPS;
    }

    /// Pushes the filter's tail at end of stream: the last ~`HALF_TAPS` input frames only reach the
    /// output once zeros follow them. Call once when the source ends.
    pub fn flush(&mut self, out: &mut Vec<[f32; 2]>) -> usize {
        if self.is_passthrough() { return 0; }
        self.process_stereo_f32(&[[0.0; 2]; HALF_TAPS], out)
    }

    /// Resamples stereo input frames into `out`, returning the number of output frames pushed.
    pub fn process_stereo_f32(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) -> usize {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return input.len();
        }
        let start_len = out.len();
        let mut consumed = 0_usize;
        while consumed < input.len() {
            while self.hist_len < TAPS && consumed < input.len() {
                let f = input[consumed];
                self.history[self.hist_len] = [
                    if f[0].is_finite() { f64::from(f[0]) } else { 0.0 },
                    if f[1].is_finite() { f64::from(f[1]) } else { 0.0 },
                ];
                self.hist_len += 1;
                consumed += 1;
            }
            if self.hist_len < TAPS {
                break;
            }
            while self.phase_pos < 1.0 {
                let pf = self.phase_pos * PHASES as f64;
                let p_idx = (pf as usize).min(PHASES - 1);
                let t = pf - p_idx as f64;
                let (row0, row1) = (&self.table[p_idx], &self.table[p_idx + 1]);
                let mut acc_l = 0.0_f64;
                let mut acc_r = 0.0_f64;
                for k in 0..TAPS {
                    let c = row0[k] + t * (row1[k] - row0[k]);
                    acc_l += self.history[k][0] * c;
                    acc_r += self.history[k][1] * c;
                }
                out.push([acc_l as f32, acc_r as f32]);
                self.phase_pos += self.ratio;
            }
            let adv = self.phase_pos.floor() as usize;
            self.phase_pos -= adv as f64;
            if adv >= self.hist_len {
                let skip = adv - self.hist_len;
                self.hist_len = 0;
                consumed = (consumed + skip).min(input.len());
            } else {
                self.history.copy_within(adv..self.hist_len, 0);
                self.hist_len -= adv;
            }
        }
        out.len() - start_len
    }
}

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0_f64;
    let mut term = 1.0_f64;
    let half_x = x * 0.5;
    for k in 1..20 {
        term *= (half_x / k as f64).powi(2);
        sum += term;
        if term < 1e-15 * sum {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::SincResampler;

    #[test]
    fn flush_emits_the_tail_so_output_length_matches_the_ratio() {
        let mut rs = SincResampler::new(44_100, 48_000);
        let input = vec![[0.5_f32; 2]; 4_410];
        let mut out = Vec::new();
        rs.process_stereo_f32(&input, &mut out);
        let before = out.len();
        rs.flush(&mut out);
        let want = 4_800_i64;
        assert!((out.len() as i64 - want).abs() <= 2, "got {} frames (before flush {before}), want ~{want}", out.len());
        // The last real input frame (DC 0.5) is still audible near the end, not cut off.
        assert!(out[out.len() - 6][0] > 0.2, "tail lost: {:?}", &out[out.len() - 8..]);
    }
}
