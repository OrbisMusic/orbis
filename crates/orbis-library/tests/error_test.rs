#![allow(clippy::unwrap_used)]
use orbis_library::{Error, apply_tag_patches, fingerprint_file};
use orbis_types::{TagPatch, Track};

#[test]
fn fingerprinting_a_missing_file_is_an_io_error() {
    let missing = std::env::temp_dir().join(format!("orbis-library-missing-{}.flac", std::process::id()));
    assert!(matches!(fingerprint_file(&missing), Err(Error::Io(_))));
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
