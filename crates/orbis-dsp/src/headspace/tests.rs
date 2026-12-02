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
