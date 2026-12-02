#![allow(clippy::unwrap_used)]
use orbis_library::{Error, RgbaImage, apply_tag_patches, fingerprint_file, scale_rgba_vimage};
use orbis_types::{TagPatch, Track};

#[test]
fn fingerprinting_a_missing_file_is_an_io_error() {
    let missing = std::env::temp_dir().join(format!("orbis-library-missing-{}.flac", std::process::id()));
    assert!(matches!(fingerprint_file(&missing), Err(Error::Io(_))));
}

#[test]
fn bad_artwork_is_rejected_with_its_reason() {
    let empty = RgbaImage { width: 0, height: 4, pixels: Vec::new() };
    let err = scale_rgba_vimage(&empty, 2, 2).unwrap_err();
    assert!(matches!(err, Error::InvalidDimensions(0, 4)));
    assert_eq!(err.to_string(), "invalid image dimensions: 0x4");
    let short = RgbaImage { width: 2, height: 2, pixels: vec![0; 4] };
    assert!(matches!(scale_rgba_vimage(&short, 1, 1), Err(Error::PixelBufferTooSmall)));
}

#[test]
fn tag_failures_keep_their_user_facing_text() {
    let missing = std::env::temp_dir().join(format!("orbis-library-no-audio-{}.mp3", std::process::id()));
    let gone = Track {
        id: "gone".into(),
        title: "Old".into(),
        album: String::new(),
        artist: String::new(),
        genre: String::new(),
        duration: 0.1,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "MP3".into(),
        is_lossy: true,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: missing.clone(),
    };
    let cue = Track { id: "cue".into(), format: "CUE".into(), ..gone.clone() };
    let patch = |id: &str| TagPatch { track_id: id.into(), title: Some("New".into()), artist: None, album: None, genre: None };
    let (_, failures) = apply_tag_patches(&[cue, gone], &[patch("cue"), patch("gone")], false);
    assert_eq!(
        failures,
        vec![
            "cue: CUE sheet tracks share one album file; edit tags on the audio file instead".to_string(),
            format!("gone: audio file must be an existing regular file: {}", missing.display()),
        ]
    );
}
