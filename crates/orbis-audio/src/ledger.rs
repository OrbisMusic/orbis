use orbis_audio_mac::MacAudioHal;
use orbis_types::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, StreamMode, Track, VolumeMode,
};

pub(crate) fn build_fidelity_ledger(
    hal: Option<&MacAudioHal>,
    device_name: &str,
    device_rate: u32,
    headroom_x: f32,
    clipped_samples: u64,
    track: &Track,
    dsp: &DspConfig,
    vol_mode: VolumeMode,
    vol: u8,
) -> FidelityLedger {
    let src_tier = if track.is_lossy {
        IntegrityTier::LossyDecoded
    } else {
        IntegrityTier::BitPerfect
    };
    let stream_mode = dsp.resolve_stream_mode(track.is_dsd, vol_mode, vol);
    let mut stages = vec![ChainStage {
        icon: "disc-3".into(),
        title: format!("{} Source", track.format),
        detail: format!(
            "{}-bit · {:.1} kHz · Stereo",
            track.bit_depth,
            f64::from(track.sample_rate) / 1000.0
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
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: format!("64-Bit Matrix DSP ({})", dsp.preset_name),
            detail: format!(
                "IEEE-754 f64 · Preamp {:+.1} dB{}",
                dsp.preamp_db,
                if dsp.crossfeed_enabled {
                    " · BS2B"
                } else {
                    ""
                }
            ),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    let expected_hw_rate = if track.is_dsd {
        if stream_mode == StreamMode::BitPerfectDoP {
            (track.sample_rate / 16).max(88_200)
        } else {
            (track.sample_rate / 32).max(44_100)
        }
    } else {
        track.sample_rate
    };
    if expected_hw_rate != device_rate {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Polyphase Sinc Resampler".into(),
            detail: format!(
                "{:.1} kHz -> {:.1} kHz Kaiser FIR",
                f64::from(expected_hw_rate) / 1000.0,
                f64::from(device_rate) / 1000.0
            ),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    let out_stage = hal
        .map(|h| h.build_output_stage(stream_mode))
        .unwrap_or(ChainStage {
            icon: "speaker".into(),
            title: device_name.to_string(),
            detail: format!(
                "CoreAudio Shared Bus · {:.1} kHz",
                f64::from(device_rate) / 1000.0
            ),
            tier: IntegrityTier::SystemResampled,
        });
    stages.push(out_stage);
    FidelityLedger {
        stages,
        compute_headroom_x: headroom_x,
        clipped_samples,
    }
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
            format: if is_dsd {
                "DSD64".into()
            } else {
                "FLAC".into()
            },
            is_lossy: false,
            is_dsd,
            wave: vec![],
            cover_path: None,
            audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn exclusive_locked_pcm_and_dop_report_bit_perfect_without_resampler() {
        let mut hal = MacAudioHal::open_default();
        hal.target.exclusive_hog = true;
        hal.target.integer_mode = true;
        hal.target.nominal_rate = 96_000;
        hal.last_rate_lock = RateLockOutcome::LockedNative(96_000);
        let pcm = build_fidelity_ledger(
            Some(&hal),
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
    }
}
