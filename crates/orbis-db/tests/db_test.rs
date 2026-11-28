use orbis_db::{OrbisStore, PersistedSession, scanner::scan_music_folder};
use orbis_types::{AiApiProvider, AiEngineConfig, AiEngineMode, DeckThemeId, Track};
use std::fs;
use std::path::PathBuf;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-db-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn sqlite_session_roundtrips_and_sanitizes_partial_json() {
    let dir = unique_temp_dir("session");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let ids = vec!["blue-hour".to_string(), "solaris".to_string()];
    let mut session = PersistedSession::default_for(&ids);
    session.volume = 88;
    session.theme = DeckThemeId::WarmAnalogAmber;
    session.slots.sidebar_blur = false;
    session.ai.mode = AiEngineMode::Api;
    session.ai.api_provider = AiApiProvider::DeepSeek;
    session.liked.push("solaris".into());
    store.save_session(&session).expect("save session");

    let loaded = store.load_session(&ids);
    assert_eq!(loaded.volume, 88);
    assert_eq!(loaded.theme, DeckThemeId::WarmAnalogAmber);
    assert!(!loaded.slots.sidebar_blur);
    assert_eq!(loaded.ai.mode, AiEngineMode::Api);
    assert_eq!(loaded.ai.api_provider, AiApiProvider::DeepSeek);
    assert_eq!(loaded.liked, vec!["solaris".to_string()]);

    // Legacy JSON missing sidebar_blur and ai still deserializes with safe defaults.
    let legacy: PersistedSession = serde_json::from_str(
        r#"{"volume":61,"slots":{"show_sidebar":true,"show_hero":false,"show_shelf":true,"show_up_next":true,"show_vu_strip":true}}"#,
    )
    .expect("legacy session json should deserialize");
    assert_eq!(legacy.volume, 61);
    assert!(legacy.slots.sidebar_blur);
    assert!(legacy.slots.show_menubar_marquee);
    assert!(!legacy.slots.show_hero);
    assert!(legacy.slots.show_vu_strip);
    assert_eq!(legacy.ai, AiEngineConfig::default());

    // Stale queue IDs are filtered cleanly and valid ones preserved.
    let subset = vec!["solaris".to_string()];
    let filtered = store.load_session(&subset);
    assert_eq!(filtered.queue, vec!["solaris".to_string()]);
    assert_eq!(filtered.slot, 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_user_tracks_batches_in_transaction_and_reloads() {
    let dir = unique_temp_dir("tracks");
    let db_path = dir.join("orbis.sqlite");
    let audio = dir.join("demo.wav");
    fs::write(&audio, b"RIFF").expect("write dummy file");

    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let tr = Track {
        id: "t-1".into(),
        title: "Track One".into(),
        album: "Album One".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 120.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "WAV".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![100; 16],
        cover_path: None,
        audio_path: audio,
    };
    let saved = store
        .save_user_tracks(std::slice::from_ref(&tr))
        .expect("save tracks");
    assert_eq!(saved, 1);

    let (loaded, _) = store.load_catalog();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "t-1");

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn scanner_skips_symlink_loops_and_unsupported_dsd_extensions() {
    use std::os::unix::fs::symlink;

    let dir = unique_temp_dir("symlink");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).expect("create sub");
    fs::write(dir.join("ok.wav"), b"RIFF0000WAVE").expect("write wav");
    fs::write(dir.join("skip.dsf"), b"DSD ").expect("write dsf");
    symlink(&dir, sub.join("loop-back")).expect("create symlink loop");

    let tracks = scan_music_folder(&dir, 50);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].format, "WAV");

    let _ = fs::remove_dir_all(&dir);
}
