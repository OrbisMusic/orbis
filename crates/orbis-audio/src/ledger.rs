use orbis_audio_mac::MacAudioHal;
use orbis_types::{ChainStage, DsdModulatorMode, DspConfig, FidelityLedger, IntegrityTier, StreamMode, Track, UpsampleMode, VolumeMode};

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_fidelity_ledger(
    hal: Option<&MacAudioHal>,
    hal_direct_active: bool,
    sdm_active: bool,
    convolver_active: bool,
    device_name: &str,
    device_rate: u32,
    headroom_x: f32,
    clipped_samples: u64,
    track: &Track,
    dsp: &DspConfig,
    vol_mode: VolumeMode,
    vol: u8,
) -> FidelityLedger {
    // The decoder works in f32 (24-bit mantissa), so >24-bit PCM sources are not carried bit-exactly.
    let truncated = !track.is_dsd && !track.is_lossy && track.bit_depth > 24;
    let src_tier = if track.is_lossy {
        IntegrityTier::LossyDecoded
    } else if truncated {
        IntegrityTier::StudioDsp64
    } else {
        IntegrityTier::BitPerfect
    };
    let mut stream_mode = dsp.resolve_stream_mode_checked(track.is_dsd, vol_mode, vol, false, convolver_active);
    if stream_mode == StreamMode::BitPerfectDoP && !crate::rate_plan::dop_carrier_fits(track.sample_rate) {
        stream_mode = StreamMode::ActiveDspF64;
    }
    let mut stages = vec![ChainStage {
        icon: "disc-3".into(),
        title: format!("{} Source", track.format),
        detail: format!(
            "{}-bit · {:.1} kHz · Stereo{}",
            track.bit_depth,
            f64::from(track.sample_rate) / 1000.0,
            if truncated { " · decoded at 24-bit precision" } else { "" }
        ),
        tier: src_tier,
    }];
    if track.is_dsd && stream_mode == StreamMode::ActiveDspF64 {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "DsdToPcm64 Interlock".into(),
            detail: "Hardware-Safe DSD -> 64-Bit f64 PCM Decimation".into(),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    if stream_mode == StreamMode::ActiveDspF64 {
        let mut extras = String::new();
        if dsp.crossfeed_enabled {
            extras.push_str(&format!(" · HeadSpace {:.0}°", dsp.headspace.sanitized().angle_deg));
        }
        if !dsp.speaker.is_identity() {
            extras.push_str(" · Speaker Align");
        }
        if convolver_active {
            extras.push_str(" · Convolution IR");
        }
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: format!("64-Bit Matrix DSP ({})", dsp.preset_name),
            detail: format!("IEEE-754 f64 · Preamp {:+.1} dB{extras}", dsp.preamp_db),
            tier: IntegrityTier::StudioDsp64,
        });
        if dsp.dither_24bit {
            stages.push(ChainStage {
                icon: "audio-lines".into(),
                title: "Pro Dither".into(),
                detail: format!("{} TPDF · {} noise shaping · exact word-length requantisation", dsp.dither.bits.label(), dsp.dither.shaping.label()),
                tier: IntegrityTier::StudioDsp64,
            });
        }
    }
    if vol_mode == VolumeMode::Dsp64Bit && vol < 100 {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Digital Volume".into(),
            detail: format!("{vol}% · IEEE-754 f64"),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    let sdm_live = !track.is_dsd
        && hal_direct_active
        && sdm_active
        && dsp.dsd_modulator != DsdModulatorMode::Off
        && hal.is_some_and(|h| h.target.exclusive_hog && h.target.dop_capable && Some(device_rate) == dsp.dsd_modulator.dop_carrier_rate());
    let expected_hw_rate = if track.is_dsd {
        if stream_mode == StreamMode::BitPerfectDoP { (track.sample_rate / 16).max(88_200) } else { (track.sample_rate / 32).max(44_100) }
    } else {
        track.sample_rate
    };
    if expected_hw_rate != device_rate {
        let tag = if sdm_live {
            "Carrier Rate · Kaiser FIR"
        } else if dsp.upsample_mode == UpsampleMode::MaxPcmPow2 && device_rate > expected_hw_rate {
            "Max Pow2 Upsample · Kaiser FIR"
        } else {
            "Kaiser FIR · 140 dB stopband"
        };
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Polyphase Sinc Resampler".into(),
            detail: format!("{:.1} kHz -> {:.1} kHz {tag}", f64::from(expected_hw_rate) / 1000.0, f64::from(device_rate) / 1000.0),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    if dsp.crossfade_secs > 0 && stream_mode != StreamMode::ActiveDspF64 {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "Crossfade".into(),
            detail: format!("Mixes the last {} s into the next album's track", dsp.crossfade_secs),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    if sdm_live {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Sigma-Delta Modulator".into(),
            detail: format!("3rd-Order CIFB 1-Bit -> {} (50% SACD Headroom)", dsp.dsd_modulator.label()),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    let out_mode = if !hal_direct_active {
        StreamMode::ActiveDspF64
    } else if sdm_live {
        StreamMode::BitPerfectDoP
    } else {
        stream_mode
    };
    let out_stage = hal.map(|h| h.build_output_stage(out_mode, device_rate)).unwrap_or(ChainStage {
        icon: "speaker".into(),
        title: device_name.to_string(),
        detail: format!("CoreAudio Shared Bus · {:.1} kHz", f64::from(device_rate) / 1000.0),
        tier: IntegrityTier::SystemResampled,
    });
    stages.push(out_stage);
    FidelityLedger { stages, compute_headroom_x: headroom_x, clipped_samples }
}

#[cfg(test)]
mod tests {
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

        hal.target.dop_capable = true;
        let sdm_cfg = DspConfig { dsd_modulator: orbis_types::DsdModulatorMode::Dsd64DoP, ..Default::default() };
        let sdm =
            build_fidelity_ledger(Some(&hal), true, true, false, "USB DAC", 176_400, 90.0, 0, &sample_track(44_100, false), &sdm_cfg, VolumeMode::Dsp64Bit, 80);
        assert_eq!(sdm.derive_tier(), IntegrityTier::StudioDsp64);
        assert!(sdm.stages.iter().any(|s| s.title == "64-Bit Sigma-Delta Modulator"));

        // If direct HAL stream refused Float32 and fell back to shared cpal, ledger must NOT claim SDM or Exclusive DoP.
        let fallback = build_fidelity_ledger(
            Some(&hal),
            false,
            false,
            false,
            "USB DAC",
            48_000,
            90.0,
            0,
            &sample_track(44_100, false),
            &sdm_cfg,
            VolumeMode::Dsp64Bit,
            80,
        );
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
}
