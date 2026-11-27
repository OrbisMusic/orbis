use orbis_dsp::{DspProcessor, dop::DopPacker};
use orbis_types::{DspConfig, PeqBand};
use std::f32::consts::PI;

#[test]
fn identity_dsp_preserves_unity_sine_and_reports_headroom() {
    let cfg = DspConfig::default();
    let mut dsp = DspProcessor::new(48_000, &cfg);
    let mut buf = vec![0.0_f32; 960];
    for (i, pair) in buf.chunks_exact_mut(2).enumerate() {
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
        bands: vec![PeqBand { freq_hz: 1_000.0, gain_db: 12.0, q: 1.0, enabled: true }],
        crossfeed_enabled: false,
        dither_24bit: false,
        preset_name: "Boost".into(),
    };
    let mut dsp = DspProcessor::new(48_000, &cfg);
    let mut buf = vec![0.0_f32; 4_800];
    for (i, pair) in buf.chunks_exact_mut(2).enumerate() {
        let s = (2.0 * PI * 1_000.0 * (i as f32) / 48_000.0).sin() * 0.8;
        pair[0] = s;
        pair[1] = s;
    }
    dsp.process_stereo_f32(&mut buf);
    assert!(dsp.clipped_samples > 0);
    assert!(buf.iter().all(|s| s.abs() <= 1.0));
}

#[test]
fn dop_silence_maintains_alternating_markers_and_0x69_payload() {
    let mut packer = DopPacker::default();
    let mut frames = [[0_u32; 2]; 4];
    packer.fill_dsd_silence_stereo(&mut frames);
    assert_eq!(frames[0][0], 0x0005_6969);
    assert_eq!(frames[1][0], 0x00FA_6969);
    assert_eq!(frames[2][0], 0x0005_6969);
    assert_eq!(frames[3][0], 0x00FA_6969);
}
