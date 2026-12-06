use super::build_fidelity_ledger;
use orbis_audio_mac::{MacAudioHal, RateLockOutcome};
use orbis_types::{DspConfig, IntegrityTier, Track, VolumeMode};
use std::path::PathBuf;

fn sample_track(sample_rate: u32, is_dsd: bool) -> Track {
    Track {
        id: "t1".into(),
        title: "Test".into(),
        album: "Alb".into(),
        artist: "Art".into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate,
        bit_depth: if is_dsd { 1 } else { 24 },
        format: if is_dsd { "DSD64".into() } else { "FLAC".into() },
        is_lossy: false,
        is_dsd,
        wave: vec![],
        cover_path: None,
        audio_path: PathBuf::from("a.flac"),
    }
}

#[test]
fn exclusive_locked_pcm_and_dop_report_bit_perfect_and_never_fake_sdm_on_shared_fallback() {
    let mut hal = MacAudioHal::open_default();
    hal.target.exclusive_hog = true;
    hal.target.integer_mode = true;
    hal.target.nominal_rate = 96_000;
    hal.last_rate_lock = RateLockOutcome::LockedNative(96_000);
    let pcm = build_fidelity_ledger(
        Some(&hal),
        true,
        false,
        false,
        "USB DAC",
        96_000,
        120.0,
        0,
        &sample_track(96_000, false),
        &DspConfig::default(),
        VolumeMode::Fixed,
        100,
    );
    assert_eq!(pcm.derive_tier(), IntegrityTier::BitPerfect);
    assert_eq!(pcm.stages.len(), 2);

    hal.target.nominal_rate = 176_400;
    hal.target.dop_capable = true;
    hal.last_rate_lock = RateLockOutcome::LockedNative(176_400);
    let dop = build_fidelity_ledger(
        Some(&hal),
        true,
        false,
        false,
        "USB DAC",
        176_400,
        120.0,
        0,
        &sample_track(2_822_400, true),
        &DspConfig::default(),
        VolumeMode::Fixed,
        100,
    );
    assert_eq!(dop.derive_tier(), IntegrityTier::BitPerfect);
    assert_eq!(dop.stages.len(), 2);

    // Without the user's DoP consent the worker decimates DSD to PCM: the ledger says so, never "DoP".
    hal.target.dop_capable = false;
    let no_consent = build_fidelity_ledger(
        Some(&hal),
        true,
        false,
        false,
        "USB DAC",
        176_400,
        120.0,
        0,
        &sample_track(2_822_400, true),
        &DspConfig::default(),
        VolumeMode::Fixed,
        100,
    );
    assert!(no_consent.stages.iter().any(|s| s.title == "DsdToPcm64 Interlock"));
    assert_ne!(no_consent.derive_tier(), IntegrityTier::BitPerfect);
    hal.target.dop_capable = true;
    let sdm_cfg = DspConfig { dsd_modulator: orbis_types::DsdModulatorMode::Dsd64DoP, ..Default::default() };
    let sdm =
        build_fidelity_ledger(Some(&hal), true, true, false, "USB DAC", 176_400, 90.0, 0, &sample_track(44_100, false), &sdm_cfg, VolumeMode::Dsp64Bit, 80);
    assert_eq!(sdm.derive_tier(), IntegrityTier::StudioDsp64);
    assert!(sdm.stages.iter().any(|s| s.title == "64-Bit Sigma-Delta Modulator"));

    // If direct HAL stream refused Float32 and fell back to shared cpal, ledger must NOT claim SDM or Exclusive DoP.
    let fallback =
        build_fidelity_ledger(Some(&hal), false, false, false, "USB DAC", 48_000, 90.0, 0, &sample_track(44_100, false), &sdm_cfg, VolumeMode::Dsp64Bit, 80);
    assert!(!fallback.stages.iter().any(|s| s.title == "64-Bit Sigma-Delta Modulator"));
    assert_eq!(fallback.derive_tier(), IntegrityTier::SystemResampled);
    assert!(fallback.stages.last().unwrap().detail.contains("48.0 kHz"));

    // A loaded IR, a >24-bit source, or DSD512 over DoP must never read as bit-perfect.
    hal.target.nominal_rate = 96_000;
    hal.last_rate_lock = RateLockOutcome::LockedNative(96_000);
    let ir = build_fidelity_ledger(
        Some(&hal),
        true,
        false,
        true,
        "USB DAC",
        96_000,
        120.0,
        0,
        &sample_track(96_000, false),
        &DspConfig::default(),
        VolumeMode::Fixed,
        100,
    );
    assert_ne!(ir.derive_tier(), IntegrityTier::BitPerfect);
    let mut t32 = sample_track(96_000, false);
    t32.bit_depth = 32;
    let deep = build_fidelity_ledger(Some(&hal), true, false, false, "USB DAC", 96_000, 120.0, 0, &t32, &DspConfig::default(), VolumeMode::Fixed, 100);
    assert_ne!(deep.derive_tier(), IntegrityTier::BitPerfect);
    hal.target.nominal_rate = 705_600;
    hal.last_rate_lock = RateLockOutcome::LockedNative(705_600);
    let dsd512 = build_fidelity_ledger(
        Some(&hal),
        true,
        false,
        false,
        "USB DAC",
        705_600,
        120.0,
        0,
        &sample_track(22_579_200, true),
        &DspConfig::default(),
        VolumeMode::Fixed,
        100,
    );
    assert_ne!(dsd512.derive_tier(), IntegrityTier::BitPerfect);
}

#[test]
fn digital_volume_below_unity_is_its_own_stage() {
    let tr = sample_track(44_100, false);
    let has_vol = |mode, vol| {
        build_fidelity_ledger(None, true, false, false, "DAC", 44_100, 1.0, 0, &tr, &DspConfig::default(), mode, vol)
            .stages
            .into_iter()
            .find(|s| s.title == "64-Bit Digital Volume")
    };
    let st = has_vol(VolumeMode::Dsp64Bit, 70).expect("volume stage");
    assert_eq!(st.tier, IntegrityTier::StudioDsp64);
    assert!(st.detail.contains("70%"));
    assert!(has_vol(VolumeMode::Dsp64Bit, 100).is_none());
    assert!(has_vol(VolumeMode::DeviceHardware, 70).is_none());
}
