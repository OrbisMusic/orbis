#![allow(clippy::unwrap_used)]
use orbis_analysis::r128_waveform::StreamingR128Waveform;
use orbis_analysis::spectrogram::compute_spectrogram;
use orbis_analysis::{Error, analyze_track_file};
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[test]
fn analysing_a_missing_file_is_a_decode_error() {
    let missing = std::env::temp_dir().join(format!("orbis-analysis-missing-{}.flac", std::process::id()));
    assert!(matches!(analyze_track_file("t", &missing), Err(Error::Decode(_))));
}

#[test]
fn invalid_loudness_sample_rate_is_a_loudness_error() {
    assert!(matches!(StreamingR128Waveform::new(u32::MAX), Err(Error::Loudness(_))));
}

#[test]
fn zero_duration_spectrogram_is_unknown_duration() {
    let res = compute_spectrogram(Path::new("unused.wav"), 0.0, 4, 4, &AtomicBool::new(false), |_, _| {});
    assert!(matches!(res, Err(Error::UnknownDuration)));
}

#[test]
fn pre_cancelled_spectrogram_returns_cancelled() {
    let wav = std::env::temp_dir().join(format!("orbis-analysis-cancel-{}.wav", std::process::id()));
    let sr: u32 = 44_100;
    let frames: u32 = 44_100;
    let data_bytes = frames * 4;
    let mut b = Vec::with_capacity(44 + data_bytes as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 4).to_le_bytes());
    b.extend_from_slice(&4_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_bytes.to_le_bytes());
    b.resize(44 + data_bytes as usize, 0);
    std::fs::write(&wav, b).unwrap();

    let res = compute_spectrogram(&wav, 1.0, 4, 4, &AtomicBool::new(true), |_, _| {});
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(res, Err(Error::Cancelled)));
}
