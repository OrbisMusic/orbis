use orbis_types::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, PeqBand, StreamMode, Track, VolumeMode,
};
use std::path::PathBuf;

#[test]
fn dop_hardware_interlock_blocks_digital_volume_on_dsd() {
    let cfg = DspConfig::default();
    assert_eq!(
        cfg.resolve_stream_mode(true, VolumeMode::Fixed, 100),
        StreamMode::BitPerfectDoP
    );
    assert_eq!(
        cfg.resolve_stream_mode(true, VolumeMode::Dsp64Bit, 80),
        StreamMode::ActiveDspF64
    );

    let active = DspConfig::warm_late_night();
    assert_eq!(
        active.resolve_stream_mode(true, VolumeMode::Fixed, 100),
        StreamMode::ActiveDspF64
    );
}

#[test]
fn fidelity_ledger_rolls_up_lowest_integrity_stage() {
    let mut ledger = FidelityLedger {
        stages: vec![
            ChainStage {
                icon: "disc-3".into(),
                title: "FLAC Source".into(),
                detail: "24-bit / 192 kHz".into(),
                tier: IntegrityTier::BitPerfect,
            },
            ChainStage {
                icon: "speaker".into(),
                title: "CoreAudio Exclusive".into(),
                detail: "Direct Integer".into(),
                tier: IntegrityTier::BitPerfect,
            },
        ],
        compute_headroom_x: 92.0,
        clipped_samples: 0,
    };
    assert_eq!(ledger.derive_tier(), IntegrityTier::BitPerfect);

    ledger.stages.insert(
        1,
        ChainStage {
            icon: "audio-lines".into(),
            title: "64-Bit Matrix PEQ".into(),
            detail: "5-band RBJ SOS".into(),
            tier: IntegrityTier::StudioDsp64,
        },
    );
    assert_eq!(ledger.derive_tier(), IntegrityTier::StudioDsp64);
}

#[test]
fn peq_clamps_out_of_range_ai_parameters_and_clusters_editions() {
    let band = PeqBand {
        freq_hz: 99_999.0,
        gain_db: 42.0,
        q: 0.001,
        enabled: true,
    }
    .clamped();
    assert_eq!(band.freq_hz, 20_000.0);
    assert_eq!(band.gain_db, 15.0);
    assert_eq!(band.q, 0.1);

    let cd = Track {
        id: "1".into(),
        title: "Waltz".into(),
        album: "Waltz for Debby (24/192 Remaster)".into(),
        artist: "Bill Evans".into(),
        genre: "Jazz".into(),
        duration: 120.0,
        sample_rate: 192_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: PathBuf::from("a.flac"),
    };
    let mut dsd = cd.clone();
    dsd.album = "Waltz for Debby [DSD64]".into();
    assert_eq!(cd.cluster_key(), dsd.cluster_key());

    let nan_band = PeqBand {
        freq_hz: f64::NAN,
        gain_db: f64::INFINITY,
        q: f64::NEG_INFINITY,
        enabled: true,
    }
    .clamped();
    assert!(nan_band.freq_hz.is_finite() && nan_band.gain_db.is_finite() && nan_band.q.is_finite());
    assert_eq!(orbis_types::format_clock(f64::NAN), "0:00");
    assert_eq!(orbis_types::format_clock(f64::INFINITY), "0:00");

    let ten = DspConfig::default();
    assert_eq!(ten.bands.len(), 10);
    assert!(ten.is_identity());
}
