use orbis_dsp::DspProcessor;
use orbis_types::{DspConfig, PeqBand};
use std::f32::consts::PI;

#[test]
fn identity_dsp_preserves_unity_sine_and_reports_headroom() {
    let cfg = DspConfig::default();
    let mut dsp = DspProcessor::new(48_000, &cfg, 1.0);
    let mut buf = vec![0.0_f32; 960];
    for (i, pair) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 1_000.0 * (i as f32) / 48_000.0).sin() * 0.5;
        pair[0] = s;
        pair[1] = s;
    }
    let orig = buf.clone();
    dsp.process_stereo_f32(&mut buf);
    for (a, b) in buf.iter().zip(orig.iter()) {
        assert!((a - b).abs() < 1e-5);
    }
    assert_eq!(dsp.clipped_samples, 0);
    assert!(dsp.last_headroom_x >= 1.0);
}

#[test]
fn positive_boost_without_preamp_counts_clips_cleanly() {
    let cfg = DspConfig {
        preamp_db: 0.0,
        bands: vec![PeqBand {
            freq_hz: 1_000.0,
            gain_db: 12.0,
            q: 1.0,
            enabled: true,
        }],
        crossfeed_enabled: false,
        dither_24bit: false,
        loudness_norm: Default::default(),
        preset_name: "Boost".into(),
    };
    let mut dsp = DspProcessor::new(48_000, &cfg, 1.0);
    let mut buf = vec![0.0_f32; 4_800];
    for (i, pair) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 1_000.0 * (i as f32) / 48_000.0).sin() * 0.8;
        pair[0] = s;
        pair[1] = s;
    }
    dsp.process_stereo_f32(&mut buf);
    assert!(dsp.clipped_samples > 0);
    assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
}

#[test]
fn startup_muted_volume_produces_zero_burst() {
    let cfg = DspConfig::default();
    let mut dsp = DspProcessor::new(48_000, &cfg, 0.0);
    let mut buf = vec![0.9_f32; 512];
    dsp.process_stereo_f32(&mut buf);
    assert!(buf.iter().all(|&s| s.abs() < 1e-6));
}

#[test]
fn nan_input_never_latches_or_poisons_biquad_state() {
    let cfg = DspConfig::warm_late_night();
    let mut dsp = DspProcessor::new(48_000, &cfg, 0.8);
    let mut dirty = vec![0.2_f32; 128];
    dirty[10] = f32::NAN;
    dirty[11] = f32::INFINITY;
    dsp.process_stereo_f32(&mut dirty);
    assert!(dirty.iter().all(|s| s.is_finite()));

    let mut clean = vec![0.0_f32; 480];
    for (i, pair) in clean.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 500.0 * (i as f32) / 48_000.0).sin() * 0.4;
        pair[0] = s;
        pair[1] = s;
    }
    dsp.process_stereo_f32(&mut clean);
    assert!(clean.iter().all(|s| s.is_finite()));
    assert!(clean.iter().any(|s| s.abs() > 0.05));
}

#[test]
fn more_than_eight_peq_bands_are_applied() {
    let mut bands = vec![
        PeqBand {
            freq_hz: 200.0,
            gain_db: 0.0,
            q: 1.0,
            enabled: false
        };
        9
    ];
    bands.push(PeqBand {
        freq_hz: 1_000.0,
        gain_db: 6.0,
        q: 1.0,
        enabled: true,
    });
    let cfg = DspConfig {
        preamp_db: 0.0,
        bands,
        crossfeed_enabled: false,
        dither_24bit: false,
        loudness_norm: Default::default(),
        preset_name: "10-Band".into(),
    };
    let mut dsp = DspProcessor::new(48_000, &cfg, 1.0);
    let mut buf = vec![0.0_f32; 2_400];
    for (i, pair) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 1_000.0 * (i as f32) / 48_000.0).sin() * 0.25;
        pair[0] = s;
        pair[1] = s;
    }
    dsp.process_stereo_f32(&mut buf);
    let max_amp = buf.iter().copied().map(f32::abs).fold(0.0_f32, f32::max);
    assert!(
        max_amp > 0.42,
        "10th band +6dB boost should raise 0.25 peak, got {max_amp}"
    );
}

#[test]
fn set_sample_rate_recomputes_active_peq_biquad_coefficients() {
    let cfg = DspConfig {
        preamp_db: 0.0,
        bands: vec![PeqBand {
            freq_hz: 4_000.0,
            gain_db: -12.0,
            q: 4.0,
            enabled: true,
        }],
        crossfeed_enabled: false,
        dither_24bit: false,
        loudness_norm: Default::default(),
        preset_name: "Notch4k".into(),
    };
    let mut switched = DspProcessor::new(48_000, &cfg, 1.0);
    switched.set_sample_rate(96_000);
    let mut native = DspProcessor::new(96_000, &cfg, 1.0);

    let mut a = vec![0.0_f32; 4_800];
    for (i, pair) in a.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 4_000.0 * (i as f32) / 96_000.0).sin() * 0.5;
        pair[0] = s;
        pair[1] = s;
    }
    let mut b = a.clone();
    switched.process_stereo_f32(&mut a);
    native.process_stereo_f32(&mut b);
    let diff = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        diff < 1e-4,
        "4kHz notch after 48k->96k rate switch must match native 96k DSP, max diff {diff}"
    );
}
