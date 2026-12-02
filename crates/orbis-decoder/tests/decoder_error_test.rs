use orbis_decoder::{AudioSource, DsdStream, Error, ExtAudioDecoder};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("orbis-dec-err-{}-{name}", std::process::id()));
    fs::write(&path, bytes).expect("write fixture");
    path
}

#[test]
fn missing_file_is_an_open_error_naming_the_path() {
    let path = Path::new("/nonexistent/orbis/missing.flac");
    let Err(Error::Open { path: p, source }) = AudioSource::open(path, 48_000) else { panic!("expected Error::Open") };
    assert_eq!(p, path);
    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
    assert!(matches!(DsdStream::open(Path::new("/nonexistent/orbis/missing.dsf")), Err(Error::Open { .. })));
}

#[test]
fn unknown_dsd_header_is_invalid_dsd() {
    let path = temp_file("bad.dsf", b"RIFF0000garbage-not-dsd");
    let err = DsdStream::open(&path).err().expect("must fail");
    let _ = fs::remove_file(&path);
    assert!(matches!(err, Error::InvalidDsd(ref m) if m == "unsupported DSD header"), "{err}");
}

#[test]
fn truncated_dsd_header_is_io() {
    let path = temp_file("short.dsf", b"DSD ");
    let err = DsdStream::open(&path).err().expect("must fail");
    let _ = fs::remove_file(&path);
    assert!(matches!(err, Error::Io(_)), "{err}");
}

#[test]
fn garbage_audio_is_a_symphonia_error() {
    let path = temp_file("bad.flac", &[0x5A; 4096]);
    let err = AudioSource::open(&path, 48_000).err().expect("must fail");
    let _ = fs::remove_file(&path);
    assert!(matches!(err, Error::Symphonia(_)), "{err}");
}

#[cfg(target_os = "macos")]
#[test]
fn audio_toolbox_rejects_empty_path_and_garbage() {
    assert!(matches!(ExtAudioDecoder::open(Path::new(""), 48_000), Err(Error::BadPath)));
    let path = temp_file("bad.m4a", &[0x5A; 4096]);
    let err = ExtAudioDecoder::open(&path, 48_000).err().expect("must fail");
    let _ = fs::remove_file(&path);
    assert!(matches!(err, Error::AudioToolbox { call: "ExtAudioFileOpenURL", .. }), "{err}");
}
