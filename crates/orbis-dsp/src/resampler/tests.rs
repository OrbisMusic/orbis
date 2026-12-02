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
