#![allow(clippy::unwrap_used)]
use orbis_db::{OrbisDb, OrbisStore, scanner::scan_music_folder};
use orbis_types::{AiApiProvider, AiEngineConfig, AiEngineMode, DeckThemeId, PersistedSession, StoreWrite, Track};
use std::fs;
use std::path::PathBuf;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-db-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

/// The ids the library shows, in "#" order.
fn visible_ids(db_path: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(db_path).expect("open raw db");
    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE visible = 1 ORDER BY lib_order").expect("prepare");
    stmt.query_map([], |r| r.get(0)).expect("query").collect::<rusqlite::Result<_>>().expect("rows")
}

/// The writer, then a read-only store on the same file (the order the app opens them in).
fn open_pair(db_path: &std::path::Path, dir: &std::path::Path) -> (OrbisDb, OrbisStore) {
    let db = OrbisDb::open(db_path).expect("open writer");
    (db, OrbisStore::open(db_path, dir.to_path_buf()).expect("open store"))
}

#[test]
fn sqlite_session_roundtrips_and_sanitizes_partial_json() {
    let dir = unique_temp_dir("session");
    let db_path = dir.join("orbis.sqlite");
    let (db, store) = open_pair(&db_path, &dir);
    let ids = vec!["blue-hour".to_string(), "solaris".to_string()];
    let mut session = PersistedSession::default_for(&ids);
    session.volume = 88;
    session.theme = DeckThemeId::WarmAnalogAmber;
    session.slots.sidebar_blur = false;
    session.ai.mode = AiEngineMode::Api;
    session.ai.api_provider = AiApiProvider::DeepSeek;
    session.liked.push("solaris".into());
    db.store(StoreWrite::Session(Box::new(session))).expect("save session");

    let loaded = store.load_session(&ids).expect("load session");
    assert_eq!(loaded.volume, 88);
    assert_eq!(loaded.theme, DeckThemeId::WarmAnalogAmber);
    assert!(!loaded.slots.sidebar_blur);
    assert_eq!(loaded.ai.mode, AiEngineMode::Api);
    assert_eq!(loaded.ai.api_provider, AiApiProvider::DeepSeek);
    assert_eq!(loaded.liked, vec!["solaris".to_string()]);

    // Legacy JSON missing sidebar_blur and ai (and carrying the removed show_vu_strip) still deserializes.
    let legacy: PersistedSession =
        serde_json::from_str(r#"{"volume":61,"slots":{"show_sidebar":true,"show_hero":false,"show_shelf":true,"show_up_next":true,"show_vu_strip":true}}"#)
            .expect("legacy session json should deserialize");
    assert_eq!(legacy.volume, 61);
    assert!(legacy.slots.sidebar_blur);
    assert!(legacy.slots.show_menubar_marquee);
    assert!(!legacy.slots.show_hero);
    assert_eq!(legacy.ai, AiEngineConfig::default());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_user_tracks_batches_in_transaction_and_reloads() {
    let dir = unique_temp_dir("tracks");
    let db_path = dir.join("orbis.sqlite");
    let audio = dir.join("demo.wav");
    fs::write(&audio, b"RIFF").expect("write dummy file");

    let (db, store) = open_pair(&db_path, &dir);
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
    let saved = db.store(StoreWrite::UserTracks(vec![tr.clone()])).expect("save tracks");
    assert!(saved);

    assert_eq!(visible_ids(&db_path), ["t-1"], "the save shows the row at once");
    let loaded = store.rows(&["t-1".to_string()]).expect("read the row");
    assert!(loaded[0].wave.is_empty(), "waves are read per track, not with the row");
    assert_eq!(store.waveform("t-1"), Some((vec![100; 16], false)), "no analysis yet: scanner placeholder");

    // Once the background analysis has saved its waveform, it replaces the placeholder.
    rusqlite::Connection::open(&db_path)
        .expect("open raw db")
        .execute_batch("UPDATE tracks SET lufs = -12.0 WHERE id = 't-1'; UPDATE track_analysis SET waveform_json = '[1,2,3]' WHERE track_id = 't-1'")
        .expect("save analysis on the catalog row");
    assert_eq!(store.waveform("t-1"), Some((vec![1, 2, 3], true)));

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

    let scan = |known: &dyn Fn(&str) -> bool, since: std::time::SystemTime| {
        let mut tracks = Vec::new();
        scan_music_folder(&dir, 50, known, since, &mut |batch: Vec<Track>| tracks.extend(batch));
        tracks
    };
    let tracks = scan(&|_| false, std::time::UNIX_EPOCH);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].format, "WAV");
    let known = |id: &str| id == tracks[0].id;
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    assert!(scan(&known, later).is_empty(), "known unchanged files are not re-read");
    assert_eq!(scan(&known, std::time::UNIX_EPOCH).len(), 1, "known files modified since the last scan are re-read");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scanner_emits_batches_of_512_and_never_holds_the_library() {
    let dir = unique_temp_dir("batches");
    // A valid WAV header with no samples.
    let wav = b"RIFF$\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x44\xac\0\0\x10\xb1\x02\0\x04\0\x10\0data\0\0\0\0";
    for i in 0..1_300 {
        fs::write(dir.join(format!("{i:04}.wav")), wav).unwrap();
    }
    let mut sizes = Vec::new();
    let total = scan_music_folder(&dir, usize::MAX, &|_| false, std::time::UNIX_EPOCH, &mut |batch: Vec<Track>| sizes.push(batch.len()));
    assert_eq!(sizes, [512, 512, 276]);
    assert_eq!(total, 1_300);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_session_json_is_backed_up_before_defaults() {
    let dir = unique_temp_dir("badsession");
    let db_path = dir.join("orbis.sqlite");
    let (db, store) = open_pair(&db_path, &dir);
    let raw = rusqlite::Connection::open(&db_path).unwrap();
    raw.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', '{\"volume\": oops')", []).unwrap();
    let loaded = store.load_session(&[]).expect("load session");
    assert_eq!(loaded.volume, PersistedSession::default().volume);
    // The writer keeps the unreadable blob before its first save replaces it.
    db.store(StoreWrite::Session(Box::new(loaded))).unwrap();
    let backup: String = raw.query_row("SELECT val FROM kv_state WHERE key = 'session_v1_bad'", [], |r| r.get(0)).unwrap();
    assert_eq!(backup, "{\"volume\": oops");
    let _ = fs::remove_dir_all(&dir);
}

fn ingest(db: &orbis_db::OrbisDb, id: &str, path: PathBuf, fp: &str) {
    let track = Track {
        id: id.into(),
        title: id.into(),
        album: "A".into(),
        artist: "B".into(),
        genre: "".into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path,
    };
    db.ingest_batch(vec![orbis_db::IngestTrack {
        facts: Default::default(),
        track,
        label: "".into(),
        fingerprint_blake3: fp.into(),
        curation: orbis_types::CurationState::Standard,
        credits: vec![],
        year: None,
    }])
    .unwrap();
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
    assert_eq!(s.library_folders, orbis_types::default_music_dir().into_iter().collect::<Vec<_>>());
    let cleared: PersistedSession = serde_json::from_str(r#"{"library_folders": []}"#).unwrap();
    assert!(cleared.library_folders.is_empty(), "a user who removed every folder must stay at zero");
}
#[path = "db_test/more.rs"]
mod more;
