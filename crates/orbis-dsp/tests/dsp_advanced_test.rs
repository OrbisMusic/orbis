use orbis_dsp::{
    Bs2bCrossfeed, Bs2bPreset, DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker,
    DsdToPcm64, DspProcessor, PartitionedConvolver, SincResampler, magnitude_response_curve,
    parse_autoeq_parametric,
};
use orbis_types::{DspConfig, PeqBand};
use std::f64::consts::PI;

#[test]
fn biquad_slewing_has_no_step_discontinuity_and_curve_matches_peak() {
    let mut dsp = DspProcessor::new(48_000, &DspConfig::default(), 1.0);
    let mut boost = DspConfig::default();
    boost.bands[2] = PeqBand::peaking(1_000.0, 9.0, 1.0, true);
    dsp.update_config(&boost, 1.0);

    let mut buf = vec![0.0_f32; 4_800];
    for (i, frame) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 1_000.0 * i as f64 / 48_000.0).sin() as f32 * 0.2;
        *frame = [s, s];
    }
    dsp.process_stereo_f32(&mut buf);
    let max_step = buf.as_chunks::<2>().0.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0_f32, f32::max);
    assert!(max_step < 0.25, "slewed transition should avoid zipper clicks, got max_step={max_step}");

    let curve = magnitude_response_curve(&boost.bands, 48_000, 64);
    assert_eq!(curve.len(), 64);
    let near_1k = curve.iter().min_by(|a, b| (a.0 - 1_000.0).abs().total_cmp(&(b.0 - 1_000.0).abs())).unwrap();
    assert!((near_1k.1 - 9.0).abs() < 0.8, "expected ~+9dB at 1kHz, got {:?}", near_1k);
}

#[test]
fn autoeq_parser_extracts_preamp_and_clamped_bands() {
    let text = "\
Preamp: -6.4 dB
Filter 1: ON LSC Fc 105 Hz Gain 4.8 dB Q 0.70
Filter 2: OFF PK Fc 3200 Hz Gain -3.1 dB Q 2.40
Filter 3: ON HSC Fc 6500 Hz Gain 22.0 dB Q 0.01
";
    let cfg = parse_autoeq_parametric("HD650 Harman", text);
    assert!((cfg.preamp_db - (-6.4)).abs() < 1e-6);
    assert_eq!(cfg.bands.len(), 3);
    assert!(cfg.bands[0].enabled);
    assert_eq!(cfg.bands[0].kind, orbis_types::PeqFilterKind::LowShelf);
    assert!(!cfg.bands[1].enabled);
    assert_eq!(cfg.bands[2].kind, orbis_types::PeqFilterKind::HighShelf);
    assert_eq!(cfg.bands[2].gain_db, 15.0);
    assert_eq!(cfg.bands[2].q, 0.1);

    // Low-shelf +6 dB @ 200 Hz must lift 40 Hz far more than 8 kHz.
    let shelf = vec![orbis_types::PeqBand { freq_hz: 200.0, gain_db: 6.0, q: 0.707, enabled: true, kind: orbis_types::PeqFilterKind::LowShelf }];
    let curve = magnitude_response_curve(&shelf, 48_000, 64);
    let low_db = curve.first().unwrap().1;
    let hi_db = curve.last().unwrap().1;
    assert!(low_db > 5.0 && hi_db.abs() < 0.4, "low shelf should boost bass ({low_db}) and leave treble flat ({hi_db})");
}

#[test]
fn bs2b_crossfeed_bleeds_low_frequency_across_channels() {
    let mut bs2b = Bs2bCrossfeed::new(48_000.0, Bs2bPreset::Default);
    let mut r_energy = 0.0_f64;
    for i in 0..2_400 {
        let l = (2.0 * PI * 200.0 * i as f64 / 48_000.0).sin() * 0.5;
        let out = bs2b.process_frame([l, 0.0]);
        if i > 400 {
            r_energy += out[1] * out[1];
        }
    }
    assert!(r_energy > 1.0, "low-freq left signal should feed right ear via HeadSpace, got {r_energy}");
}

#[test]
fn partitioned_convolution_identity_and_ir_crossfade() {
    let mut ir = vec![0.0_f64; 512];
    ir[0] = 1.0;
    let mut conv = PartitionedConvolver::new(&ir, &ir, 128, 48_000.0);
    let latency = 128; // one partition block
    let mut input = vec![0.0_f64; 1_024];
    for (i, s) in input.iter_mut().enumerate() {
        *s = (2.0 * PI * 440.0 * i as f64 / 48_000.0).sin() * 0.5;
    }
    let mut output = Vec::with_capacity(input.len());
    for &x in &input {
        output.push(conv.process_frame([x, x])[0]);
    }
    for i in latency..input.len() {
        let err = (output[i] - input[i - latency]).abs();
        assert!(err < 1e-6, "identity convolution mismatch at {i}: err={err}");
    }

    let mut half_ir = vec![0.0_f64; 512];
    half_ir[0] = 0.5;
    conv.swap_ir(&half_ir, &half_ir);
    for _ in 0..2_000 {
        let y = conv.process_frame([0.5, 0.5]);
        assert!(y[0].is_finite() && y[0].abs() <= 1.0);
    }
}

#[test]
fn dop_packer_alternates_markers_and_emits_0x69_silence() {
    let mut packer = DoPPacker::new();
    let mut words = Vec::new();
    packer.emit_silence(4, &mut words);
    assert_eq!(words.len(), 4);
    assert_eq!((words[0][0] >> 16) as u8, DOP_MARKER_EVEN);
    assert_eq!((words[1][0] >> 16) as u8, DOP_MARKER_ODD);
    assert_eq!((words[0][0] & 0xFFFF) as u16, u16::from_be_bytes([DSD_SILENCE_BYTE; 2]));
    assert_eq!((words[3][1] >> 16) as u8, DOP_MARKER_ODD);

    let mut dec = DsdToPcm64::new(4);
    let mut pcm = Vec::new();
    // 512 bytes: longer than the FIR's group delay (~96 bytes) so the DC level has settled.
    let ones = vec![0xFF_u8; 512];
    let zeros = vec![0x00_u8; 512];
    dec.decimate_stereo(&ones, &zeros, &mut pcm);
    assert_eq!(pcm.len(), 128);
    assert!(pcm.last().unwrap()[0] > 0.7);
    assert!(pcm.last().unwrap()[1] < -0.7);
}

#[test]
fn sinc_resampler_rejects_ultrasonic_aliasing_and_meter_tap_populates_spectrum() {
    let mut rs = SincResampler::new(96_000, 48_000);
    let mk_tone = |freq: f64| -> Vec<[f32; 2]> {
        (0..4_096).map(|i| {
            let s = (2.0 * PI * freq * i as f64 / 96_000.0).sin() as f32 * 0.5;
            [s, s]
        }).collect()
    };
    let mut out_in = Vec::new();
    rs.process_stereo_f32(&mk_tone(1_000.0), &mut out_in);
    rs.reset();
    let mut out_ultra = Vec::new();
    rs.process_stereo_f32(&mk_tone(40_000.0), &mut out_ultra);

    let rms = |v: &[[f32; 2]]| -> f64 {
        let s: f64 = v.iter().skip(64).map(|f| f64::from(f[0]) * f64::from(f[0])).sum();
        (s / (v.len().saturating_sub(64).max(1) as f64)).sqrt()
    };
    assert!(rms(&out_ultra) < rms(&out_in) * 0.05, "expected strong stopband attenuation");

    let mut dsp = DspProcessor::new(48_000, &DspConfig::default(), 1.0);
    let tap = dsp.meter_tap();
    let mut buf = vec![0.0_f32; 2_048];
    for (i, frame) in buf.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let s = (2.0 * PI * 1_000.0 * i as f64 / 48_000.0).sin() as f32 * 0.6;
        *frame = [s, s];
    }
    dsp.process_stereo_f32(&mut buf);
    let snap = tap.snapshot();
    assert_eq!(snap.spectrum_64.len(), 64);
    assert!(snap.peak_db[0] > -10.0);
    assert!(snap.spectrum_64.iter().any(|&b| b > 80), "1kHz tone should light up spectrum bins");
}
