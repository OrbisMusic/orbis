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
    // The same downgrade the worker applies (`resolve_mode`): without DoP consent the DSD is decimated to PCM.
    if stream_mode == StreamMode::BitPerfectDoP && !(crate::rate_plan::dop_carrier_fits(track.sample_rate) && hal.is_some_and(MacAudioHal::dop_allowed)) {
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
        if stream_mode == StreamMode::BitPerfectDoP {
            (track.sample_rate / 16).max(88_200)
        } else {
            orbis_decoder::dsf_dff::dsd_pcm_output_rate(track.sample_rate)
        }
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
#[allow(clippy::unwrap_used)]
mod tests;
