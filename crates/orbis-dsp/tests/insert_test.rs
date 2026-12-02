use orbis_dsp::DspProcessor;
use orbis_types::{DitherBits, DitherConfig, DspConfig, NoiseShaping};

fn cfg(dither: bool) -> DspConfig {
    DspConfig { dither_24bit: dither, dither: DitherConfig { bits: DitherBits::Bits16, shaping: NoiseShaping::Off }, ..Default::default() }
}

#[test]
fn insert_sees_unclipped_signal_and_dither_runs_after_it() {
    let mut dsp = DspProcessor::new(48_000, &cfg(true), 1.0);
    let mut buf: Vec<f32> = (0..512).map(|i| 0.3 * ((i as f32) * 0.05).sin()).collect();
    let mut seen_peak = 0.0_f32;
    dsp.process_stereo_f32_with(&mut buf, &mut |b: &mut [f32]| {
        for s in b.iter_mut() {
            *s *= 4.0;
            seen_peak = seen_peak.max(s.abs());
        }
    });
    assert!(seen_peak > 1.0, "the plugin must get headroom above full scale, saw {seen_peak}");
    for &s in &buf {
        assert!(s.abs() <= 1.0, "clip guard after the insert");
        let k = f64::from(s) * 32_768.0;
        assert!((k - k.round()).abs() < 1e-6, "dither must requantise the plugin output: {s}");
    }
    assert!(dsp.clipped_samples > 0);
}

#[test]
fn identity_insert_matches_the_plain_path() {
    let input: Vec<f32> = (0..1_024).map(|i| 0.5 * ((i as f32) * 0.01).sin()).collect();
    let (mut a, mut b) = (input.clone(), input);
    DspProcessor::new(48_000, &cfg(false), 1.0).process_stereo_f32(&mut a);
    DspProcessor::new(48_000, &cfg(false), 1.0).process_stereo_f32_with(&mut b, &mut |_: &mut [f32]| {});
    assert_eq!(a, b);
}
