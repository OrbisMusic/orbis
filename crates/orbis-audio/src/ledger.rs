use orbis_audio_mac::MacAudioHal;
use orbis_types::{ChainStage, DspConfig, FidelityLedger, IntegrityTier, StreamMode, Track, VolumeMode};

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
    let src_tier = if track.is_lossy { IntegrityTier::LossyDecoded } else { IntegrityTier::BitPerfect };
    let stream_mode = dsp.resolve_stream_mode(track.is_dsd, vol_mode, vol);
    let mut stages = vec![ChainStage {
        icon: "disc-3".into(),
        title: format!("{} Source", track.format),
        detail: format!("{}-bit · {:.1} kHz · Stereo", track.bit_depth, f64::from(track.sample_rate) / 1000.0),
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
            detail: format!("IEEE-754 f64 · Preamp {:+.1} dB{}", dsp.preamp_db, if dsp.crossfeed_enabled { " · BS2B" } else { "" }),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    if track.sample_rate != device_rate {
        stages.push(ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Polyphase Sinc Resampler".into(),
            detail: format!("{:.1} kHz -> {:.1} kHz Kaiser FIR", f64::from(track.sample_rate) / 1000.0, f64::from(device_rate) / 1000.0),
            tier: IntegrityTier::StudioDsp64,
        });
    }
    let out_stage = hal.map(|h| h.build_output_stage(stream_mode)).unwrap_or(ChainStage {
        icon: "speaker".into(),
        title: device_name.to_string(),
        detail: format!("CoreAudio Shared Bus · {:.1} kHz", f64::from(device_rate) / 1000.0),
        tier: IntegrityTier::SystemResampled,
    });
    stages.push(out_stage);
    FidelityLedger { stages, compute_headroom_x: headroom_x, clipped_samples }
}
