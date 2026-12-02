//! A read that fails mid-track (a dropped NAS, an unplugged disk) is kept as the track's read error; a file that just
//! ends early is not an error.

use super::*;
use crate::test_wav::{CutReader, wav};
use std::io::ErrorKind;

const FRAMES: usize = 48_000;

/// Reads `source` to its end and returns the frames read.
fn frames_to_end(source: &mut AudioSource) -> usize {
    let (mut block, mut frames) = (vec![0.0_f32; 2_048], 0);
    loop {
        match source.fill_stereo(&mut block) {
            0 => return frames,
            n => frames += n,
        }
    }
}

/// A second of 48 kHz stereo silence cut after a quarter of its audio, played to the end.
fn play_cut(fail: Option<ErrorKind>) -> (AudioSource, usize) {
    let mut bytes = wav(48_000, 2, &[0; FRAMES * 2]);
    bytes.truncate(44 + FRAMES);
    let mut source = AudioSource::open_stream(CutReader::new(bytes, fail), "wav", 48_000).unwrap();
    let frames = frames_to_end(&mut source);
    (source, frames)
}

/// A file of `bytes` on disk, for the decoders that open paths.
fn temp_file(tag: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("orbis-dec-{tag}-{}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn io_error_mid_track_is_not_end_of_stream() {
    let (mut source, frames) = play_cut(Some(ErrorKind::BrokenPipe));
    assert!(source.ended, "the track still ends where the read failed");
    assert!(frames < FRAMES, "{frames}");
    assert!(source.read_error().is_some_and(|e| !e.is_empty()));
    assert!(source.take_read_error().is_some());
    assert_eq!(source.read_error(), None, "taking the error consumes it");
}

#[test]
fn truncated_file_still_ends_silently() {
    let (source, frames) = play_cut(None);
    assert!(source.ended && frames > 0 && frames < FRAMES, "{frames}");
    assert_eq!(source.read_error(), None);
}

#[test]
fn a_full_read_is_not_a_read_error() {
    let mut source = AudioSource::open_stream(CutReader::new(wav(48_000, 2, &[0; FRAMES * 2]), None), "wav", 48_000).unwrap();
    assert!(frames_to_end(&mut source) > 0);
    assert_eq!(source.read_error(), None);
}

#[test]
fn a_seek_forgets_the_read_error() {
    let path = temp_file("seek.wav", &wav(48_000, 1, &[0; FRAMES]));
    let mut source = AudioSource::open(&path, 48_000).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(source.path, path);
    let SourceKind::Symphonia(s) = &mut source.kind else { panic!("WAV opens with Symphonia") };
    s.read_error = Some("host is down".into());
    assert!(source.seek(0.0));
    assert_eq!(source.read_error(), None);
}

/// Truncates `bytes` mid-file, reads it to the end through AudioToolbox, and expects no read error.
#[cfg(target_os = "macos")]
fn audio_toolbox_truncated_ends_silently(tag: &str, mut bytes: Vec<u8>) {
    bytes.truncate(bytes.len() / 2);
    let path = temp_file(tag, &bytes);
    let mut dec = ExtAudioDecoder::open(&path, 48_000).unwrap();
    let _ = std::fs::remove_file(&path);
    let (mut block, mut samples) = (vec![0.0_f32; 4_096], 0);
    loop {
        match dec.fill_stereo(&mut block) {
            0 => break,
            n => samples += n,
        }
    }
    assert!(samples > 0);
    assert_eq!(dec.read_error, None, "a truncated file ends silently");
}

#[cfg(target_os = "macos")]
#[test]
fn a_truncated_wav_read_by_audio_toolbox_ends_silently() {
    audio_toolbox_truncated_ends_silently("cut.wav", wav(48_000, 2, &[0; FRAMES * 2]));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs an m4a fixture"]
fn a_truncated_m4a_ends_silently() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/short.m4a");
    audio_toolbox_truncated_ends_silently("cut.m4a", std::fs::read(fixture).unwrap());
}
