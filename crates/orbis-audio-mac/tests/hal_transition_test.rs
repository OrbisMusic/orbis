use orbis_audio_mac::{
    DiskVolumeWatcher, DrainBarrier, HogGuard, HogStatus, MacAudioHal, RateLockOutcome,
    SleepAssertion, list_output_devices, lock_nominal_sample_rate,
};
use orbis_dsp::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker};
use orbis_types::{IntegrityTier, StreamMode};

#[test]
fn enumerates_output_devices_and_respects_hog_safety() {
    let devs = list_output_devices();
    assert!(!devs.is_empty(), "should report at least one output device");
    let invalid = HogGuard::acquire(0, true);
    assert!(!invalid.is_exclusive());
    let bypassed = HogGuard::acquire(0, false);
    assert_eq!(bypassed.status, HogStatus::DebugBypassed);
    assert!(!bypassed.is_exclusive());
}

#[test]
fn drain_barrier_emits_exact_resync_delay_for_pcm_and_dop() {
    let mut barrier = DrainBarrier::new(50);
    assert_eq!(
        barrier.trigger_if_needed(
            44_100,
            44_100,
            StreamMode::BitPerfectPcm,
            StreamMode::BitPerfectPcm
        ),
        0
    );
    let scheduled = barrier.trigger_if_needed(
        44_100,
        192_000,
        StreamMode::BitPerfectPcm,
        StreamMode::BitPerfectPcm,
    );
    assert_eq!(scheduled, 9_600);

    let mut pcm_buf = vec![[1.0_f32; 2]; 1_000];
    let emitted = barrier.emit_pcm_silence(&mut pcm_buf);
    assert_eq!(emitted, 1_000);
    assert!(pcm_buf.iter().all(|&f| f == [0.0, 0.0]));
    assert_eq!(barrier.remaining_frames(), 8_600);

    let dop_frames = barrier.trigger_if_needed(
        192_000,
        176_400,
        StreamMode::BitPerfectPcm,
        StreamMode::BitPerfectDoP,
    );
    assert_eq!(dop_frames, 8_820);
    let mut packer = DoPPacker::new();
    let mut dop_out = Vec::new();
    let got = barrier.emit_dop_silence(&mut packer, 4, &mut dop_out);
    assert_eq!(got, 4);
    assert_eq!((dop_out[0][0] >> 16) as u8, DOP_MARKER_EVEN);
    assert_eq!((dop_out[1][0] >> 16) as u8, DOP_MARKER_ODD);
    assert_eq!(
        (dop_out[0][0] & 0xFFFF) as u16,
        u16::from_be_bytes([DSD_SILENCE_BYTE; 2])
    );
}

#[test]
fn unsupported_rate_falls_back_cleanly_and_hal_reports_ledger_stage() {
    let outcome = lock_nominal_sample_rate(0, 768_000, &[44_100, 48_000], 50);
    assert!(matches!(
        outcome,
        RateLockOutcome::FallbackShared {
            requested: 768_000,
            ..
        }
    ));

    let mut hal = MacAudioHal::open_default();
    hal.set_playback_active(true);
    let stage = hal.build_output_stage(StreamMode::BitPerfectPcm);
    assert_eq!(stage.tier, IntegrityTier::SystemResampled);
    hal.set_playback_active(false);

    let sleep = SleepAssertion::acquire("Orbis Unit Test");
    #[cfg(target_os = "macos")]
    assert!(sleep.is_active());
    drop(sleep);

    let watcher = DiskVolumeWatcher::start();
    let _ = watcher.take_changed();
    drop(watcher);
}
