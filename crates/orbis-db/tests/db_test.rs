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

    // Legacy JSON missing sidebar_blur and ai (and carrying the removed show_vu_strip) still deserializes.
    let legacy: PersistedSession = serde_json::from_str(
        r#"{"volume":61,"slots":{"show_sidebar":true,"show_hero":false,"show_shelf":true,"show_up_next":true,"show_vu_strip":true}}"#,
    )
    .expect("legacy session json should deserialize");
    assert_eq!(legacy.volume, 61);
    assert!(legacy.slots.sidebar_blur);
    assert!(legacy.slots.show_menubar_marquee);
    assert!(!legacy.slots.show_hero);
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
    let saved = store.save_user_tracks(std::slice::from_ref(&tr)).expect("save tracks");
    assert_eq!(saved, 1);

    let (loaded, _) = store.load_catalog();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "t-1");
    assert_eq!(loaded[0].wave, vec![100; 16], "no analysis yet: scanner placeholder stays");
    assert_eq!(store.analysed_waveform("t-1"), None);

    // Once the background analysis has saved its waveform, it replaces the placeholder.
    rusqlite::Connection::open(&db_path)
        .expect("open raw db")
        .execute(
            "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, cluster_key, edition_label, audio_path, lufs, waveform_json) \
             VALUES ('t-1', 'Track One', 'Album One', 'Artist', 'Jazz', 120.0, 48000, 24, 'WAV', 'ck', 'ed', 'demo.wav', -12.0, '[1,2,3]')",
            [],
        )
        .expect("insert analysed row");
    assert_eq!(store.analysed_waveform("t-1"), Some(vec![1, 2, 3]));
    let (loaded, _) = store.load_catalog();
    assert_eq!(loaded[0].wave, vec![1, 2, 3]);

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

    let tracks = scan_music_folder(&dir, 50, &Default::default(), std::time::UNIX_EPOCH);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].format, "WAV");
    let known = std::collections::HashSet::from([tracks[0].id.clone()]);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    assert!(scan_music_folder(&dir, 50, &known, later).is_empty(), "known unchanged files are not re-read");
    assert_eq!(scan_music_folder(&dir, 50, &known, std::time::UNIX_EPOCH).len(), 1, "known files modified since the last scan are re-read");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_session_json_is_backed_up_before_defaults() {
    let dir = unique_temp_dir("badsession");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let raw = rusqlite::Connection::open(&db_path).unwrap();
    raw.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', '{\"volume\": oops')", []).unwrap();
    let loaded = store.load_session(&[]);
    assert_eq!(loaded.volume, PersistedSession::default().volume);
    let backup: String = raw.query_row("SELECT val FROM kv_state WHERE key = 'session_v1_bad'", [], |r| r.get(0)).unwrap();
    assert_eq!(backup, "{\"volume\": oops");
    let _ = fs::remove_dir_all(&dir);
}

fn ingest(db: &orbis_db::OrbisDb, id: &str, path: PathBuf, fp: &str) {
    let track = Track {
        id: id.into(), title: id.into(), album: "A".into(), artist: "B".into(), genre: "".into(), duration: 1.0,
        sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: vec![],
        cover_path: None, audio_path: path,
    };
    db.ingest_batch(vec![orbis_db::IngestTrack { facts: Default::default(),
        track, label: "".into(), fingerprint_blake3: fp.into(),
        curation: orbis_types::CurationState::Standard, credits: vec![], year: None,
    }]).unwrap();
}

#[test]
fn relink_ignores_copies_and_volume_reconcile_is_per_prefix() {
    let dir = unique_temp_dir("relink");
    let db = orbis_db::OrbisDb::open(&dir.join("lib.sqlite")).unwrap();
    let (orig, copy) = (dir.join("a.flac"), dir.join("copy.flac"));
    fs::write(&orig, b"same").unwrap();
    fs::write(&copy, b"same").unwrap();
    ingest(&db, "t1", orig.clone(), "fp1");
    assert!(!db.relink_by_fingerprint("fp1", &copy).unwrap(), "a copy must not steal the original's row");
    fs::remove_file(&orig).unwrap();
    assert!(db.relink_by_fingerprint("fp1", &copy).unwrap(), "a real move relinks");

    ingest(&db, "v1", PathBuf::from("/Volumes/Ext_1/x.flac"), "");
    ingest(&db, "v2", PathBuf::from("/Volumes/Ext_1/sub/y.flac"), "");
    ingest(&db, "v3", PathBuf::from("/Volumes/ExtA1/z.flac"), "");
    assert_eq!(db.set_volumes_online(vec![("Ext_1".into(), false)]).unwrap(), 2, "only the exact prefix, `_` is literal");
    assert_eq!(db.set_volumes_online(vec![("Ext_1".into(), false)]).unwrap(), 0, "no-op when unchanged");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn session_without_library_folders_defaults_to_music_dir() {
    let s: PersistedSession = serde_json::from_str(r#"{"volume": 50}"#).unwrap();
    assert_eq!(s.library_folders, orbis_db::default_music_dir().into_iter().collect::<Vec<_>>());
    let cleared: PersistedSession = serde_json::from_str(r#"{"library_folders": []}"#).unwrap();
    assert!(cleared.library_folders.is_empty(), "a user who removed every folder must stay at zero");
}

#[test]
fn unknown_theme_name_keeps_the_rest_of_the_session() {
    let mut session = PersistedSession::default_for(&["a".to_string()]);
    session.liked.push("a".into());
    let mut v = serde_json::to_value(&session).unwrap();
    v["theme"] = "ThemeFromANewerBuild".into();
    let loaded: PersistedSession = serde_json::from_value(v).expect("session still parses");
    assert_eq!(loaded.theme, DeckThemeId::ObsidianLavender);
    assert_eq!(loaded.liked, vec!["a".to_string()]);
}
