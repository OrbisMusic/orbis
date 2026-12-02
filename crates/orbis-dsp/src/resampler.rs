use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

/// Base FIR length at unity/up-sampling ratios. Kaiser β 14.5 over 256 taps gives ~140 dB stopband
/// with a 3.6 % transition: passband flat to 20.4 kHz at 44.1 kHz, images below 24-bit noise.
const BASE_TAPS: usize = 256;
const MAX_TAPS: usize = 2_048;
/// Linear blending between 2048 phases keeps coefficient interpolation error near -140 dB.
const BASE_PHASES: usize = 2_048;
const MIN_PHASES: usize = 256;
const KAISER_BETA: f64 = 14.5;
/// Filter centre as a fraction of the lower Nyquist-normalised rate: stopband edge lands exactly at Nyquist.
const CUTOFF: f64 = 0.482;

/// Shared, immutable polyphase kernel: `(phases + 1) * taps` coefficients, row-major by phase.
struct Kernel {
    taps: usize,
    phases: usize,
    coeffs: Vec<f64>,
}

impl Kernel {
    fn build(ratio: f64) -> Self {
        let down = ratio.max(1.0);
        // Down-sampling narrows the cutoff, so taps grow with the ratio to keep the same transition in output units.
        let taps = (((BASE_TAPS as f64 * down).ceil() as usize).div_ceil(8) * 8).clamp(BASE_TAPS, MAX_TAPS);
        // A narrower cutoff makes phase interpolation more accurate, so fewer phases hold the same error.
        let phases = ((BASE_PHASES as f64 / down) as usize).max(MIN_PHASES);
        let half = taps / 2;
        let cutoff = CUTOFF / down;
        let i0_beta = bessel_i0(KAISER_BETA);
        let mut coeffs = vec![0.0_f64; (phases + 1) * taps];
        for (p, row) in coeffs.chunks_exact_mut(taps).enumerate() {
            let frac = p as f64 / phases as f64;
            let mut sum = 0.0_f64;
            for (k, slot) in row.iter_mut().enumerate() {
                let x = (k as f64 - (half as f64 - 1.0)) - frac;
                let w_arg = (x / half as f64).clamp(-1.0, 1.0);
                let win = bessel_i0(KAISER_BETA * (1.0 - w_arg * w_arg).max(0.0).sqrt()) / i0_beta;
                let s = if x.abs() < 1e-12 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
                *slot = s * win;
                sum += *slot;
            }
            if sum.abs() > 1e-12 {
                for slot in row.iter_mut() {
                    *slot /= sum;
                }
            }
        }
        Self { taps, phases, coeffs }
    }

    /// Kernels are ~4 MB and cost a few ms to build, so each rate pair is built once per process.
    fn shared(src_rate: u32, out_rate: u32) -> Arc<Self> {
        type Cache = Mutex<Vec<((u32, u32), Arc<Kernel>)>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
        let mut guard = cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, k)) = guard.iter().find(|(key, _)| *key == (src_rate, out_rate)) {
            return Arc::clone(k);
        }
        let k = Arc::new(Self::build(f64::from(src_rate) / f64::from(out_rate)));
        // shortcut: unbounded only in theory; a session sees a handful of rate pairs. Cap at 16 to be safe.
        if guard.len() >= 16 {
            guard.remove(0);
        }
        guard.push(((src_rate, out_rate), Arc::clone(&k)));
        k
    }
}

/// Mastering-grade 64-bit Kaiser-windowed polyphase sinc resampler (linear-phase FIR, ~140 dB stopband,
/// ratio-scaled anti-alias filter when down-sampling).
pub struct SincResampler {
    src_rate: u32,
    out_rate: u32,
    ratio: f64,
    phase_pos: f64,
    kernel: Arc<Kernel>,
    history: Vec<[f64; 2]>,
    hist_len: usize,
}

impl SincResampler {
    pub fn new(src_rate: u32, out_rate: u32) -> Self {
        let sr = src_rate.clamp(8_000, 768_000);
        let or = out_rate.clamp(8_000, 768_000);
        let kernel = if sr == or { Arc::new(Kernel { taps: 2, phases: 1, coeffs: vec![0.0; 4] }) } else { Kernel::shared(sr, or) };
        let taps = kernel.taps;
        Self { src_rate: sr, out_rate: or, ratio: f64::from(sr) / f64::from(or), phase_pos: 0.0, kernel, history: vec![[0.0; 2]; taps * 2], hist_len: taps / 2 }
    }

    /// Group delay in input frames (linear-phase FIR centre).
    pub fn latency_frames(&self) -> usize {
        if self.is_passthrough() { 0 } else { self.kernel.taps / 2 }
    }

    pub fn is_passthrough(&self) -> bool {
        self.src_rate == self.out_rate
    }

    pub fn reset(&mut self) {
        self.phase_pos = 0.0;
        self.history.fill([0.0; 2]);
        self.hist_len = self.kernel.taps / 2;
    }

    /// Pushes the filter's tail at end of stream: the last ~`taps / 2` input frames only reach the
    /// output once zeros follow them. Call once when the source ends.
    pub fn flush(&mut self, out: &mut Vec<[f32; 2]>) -> usize {
        if self.is_passthrough() {
            return 0;
        }
        let tail = vec![[0.0_f32; 2]; self.kernel.taps / 2];
        self.process_stereo_f32(&tail, out)
    }

    /// Resamples stereo input frames into `out`, returning the number of output frames pushed.
    pub fn process_stereo_f32(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) -> usize {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return input.len();
        }
        let start_len = out.len();
        let kernel = Arc::clone(&self.kernel);
        let (taps, phases) = (kernel.taps, kernel.phases);
        let mut consumed = 0_usize;
        while consumed < input.len() {
            while self.hist_len < taps && consumed < input.len() {
                let f = input[consumed];
                self.history[self.hist_len] = [if f[0].is_finite() { f64::from(f[0]) } else { 0.0 }, if f[1].is_finite() { f64::from(f[1]) } else { 0.0 }];
                self.hist_len += 1;
                consumed += 1;
            }
            if self.hist_len < taps {
                break;
            }
            while self.phase_pos < 1.0 {
                let pf = self.phase_pos * phases as f64;
                let p_idx = (pf as usize).min(phases - 1);
                let t = pf - p_idx as f64;
                let row0 = &kernel.coeffs[p_idx * taps..(p_idx + 1) * taps];
                let row1 = &kernel.coeffs[(p_idx + 1) * taps..(p_idx + 2) * taps];
                // Two dot products blended afterwards == per-tap coefficient blending, but vectorises.
                let (mut a0, mut a1) = ([0.0_f64; 2], [0.0_f64; 2]);
                for ((h, c0), c1) in self.history[..taps].iter().zip(row0).zip(row1) {
                    a0[0] += h[0] * c0;
                    a0[1] += h[1] * c0;
                    a1[0] += h[0] * c1;
                    a1[1] += h[1] * c1;
                }
                let acc_l = a0[0] + t * (a1[0] - a0[0]);
                let acc_r = a0[1] + t * (a1[1] - a0[1]);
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
    for k in 1..80 {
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

    /// Least-squares fits a sine at `freq` to `y` and returns residual/fundamental in dB (THD+N).
    fn thd_n_db(y: &[f64], freq: f64, rate: f64) -> f64 {
        let (mut ss, mut cc, mut sc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let w = 2.0 * std::f64::consts::PI * freq * i as f64 / rate;
            let (s, c) = w.sin_cos();
            ss += s * s;
            cc += c * c;
            sc += s * c;
            ys += v * s;
            yc += v * c;
        }
        let det = ss * cc - sc * sc;
        let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
        let mut err = 0.0;
        for (i, v) in y.iter().enumerate() {
            let w = 2.0 * std::f64::consts::PI * freq * i as f64 / rate;
            err += (v - (a * w.sin() + b * w.cos())).powi(2);
        }
        let sig = (a * a + b * b) / 2.0 * y.len() as f64;
        10.0 * (err / sig).log10()
    }

    fn run(src: u32, dst: u32, freq: f64, secs: f64) -> Vec<f64> {
        let mut rs = SincResampler::new(src, dst);
        let n = (f64::from(src) * secs) as usize;
        let input: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let s = (0.5 * (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(src)).sin()) as f32;
                [s, s]
            })
            .collect();
        let mut out = Vec::new();
        rs.process_stereo_f32(&input, &mut out);
        // Drop the filter warm-up and the trailing edge.
        let skip = rs.latency_frames() * 2 * dst as usize / src as usize + 64;
        out[skip..out.len() - skip].iter().map(|f| f64::from(f[0])).collect()
    }

    #[test]
    fn passband_tone_is_reconstructed_below_f32_noise() {
        // f32 I/O bounds the floor at ~-140 dB; the filter itself must not be the limit.
        for (src, dst) in [(44_100, 48_000), (48_000, 44_100), (44_100, 176_400), (96_000, 44_100)] {
            let db = thd_n_db(&run(src, dst, 997.0, 0.25), 997.0, f64::from(dst));
            assert!(db < -125.0, "{src}->{dst}: THD+N {db:.1} dB");
        }
    }

    #[test]
    fn content_above_the_target_nyquist_is_rejected() {
        // 25 kHz cannot exist at 48 kHz: it must vanish, not alias to 23 kHz.
        let y = run(96_000, 48_000, 25_000.0, 0.25);
        let rms = (y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64).sqrt();
        let db = 20.0 * (rms / (0.5 / 2_f64.sqrt())).log10();
        assert!(db < -125.0, "alias residue {db:.1} dB");
    }
}
