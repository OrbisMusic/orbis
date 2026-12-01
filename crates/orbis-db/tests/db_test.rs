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
        .execute("UPDATE tracks SET lufs = -12.0, waveform_json = '[1,2,3]' WHERE id = 't-1'", [])
        .expect("save analysis on the catalog row");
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

fn catalog_track(id: &str, title: &str, audio: PathBuf) -> Track {
    Track {
        id: id.into(), title: title.into(), album: "Album".into(), artist: "Artist".into(), genre: "Jazz".into(),
        duration: 61.5, sample_rate: 96_000, bit_depth: 24, format: "flac".into(), is_lossy: false, is_dsd: false,
        wave: vec![7, 8, 9], cover_path: None, audio_path: audio,
    }
}

/// The pre-table loader: `user_tracks` payloads newest first, analysed waves overlaid, format uppercased, titles capitalized.
fn load_from_payloads(db_path: &std::path::Path) -> Vec<Track> {
    let raw = rusqlite::Connection::open(db_path).unwrap();
    let mut stmt = raw.prepare("SELECT payload FROM user_tracks ORDER BY rowid DESC").unwrap();
    let mut tracks: Vec<Track> =
        stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|p| serde_json::from_str(&p.unwrap()).unwrap()).collect();
    for t in &mut tracks {
        if let Ok(json) = raw.query_row("SELECT waveform_json FROM tracks WHERE id = ?1 AND lufs IS NOT NULL", [&t.id], |r| r.get::<_, String>(0)) {
            t.wave = serde_json::from_str(&json).unwrap();
        }
        t.format = t.format.to_uppercase();
        orbis_db::scanner::capitalize_words(&mut t.title);
    }
    tracks
}

#[test]
fn load_matches_payload_loader() {
    let dir = unique_temp_dir("load-match");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let audio: Vec<PathBuf> = (0..3).map(|i| dir.join(format!("{i}.flac"))).collect();
    for p in &audio { fs::write(p, b"fLaC").unwrap(); }
    let tracks = [
        catalog_track("a", "first song", audio[0].clone()),
        catalog_track("b", "second song", audio[1].clone()),
        catalog_track("c", "third song", audio[2].clone()),
    ];
    store.save_user_tracks(&tracks).unwrap();
    store.save_user_tracks(std::slice::from_ref(&tracks[0])).unwrap();
    rusqlite::Connection::open(&db_path).unwrap()
        .execute("UPDATE tracks SET lufs = -14.0, waveform_json = '[4,5,6]' WHERE id = 'b'", []).unwrap();

    let expected = load_from_payloads(&db_path);
    let (loaded, _) = store.load_catalog();
    assert_eq!(loaded.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "c", "b"]);
    assert_eq!(loaded, expected);
    assert_eq!(loaded[2].wave, vec![4, 5, 6]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_skips_rows_without_scan_order() {
    let dir = unique_temp_dir("load-ingest-only");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let audio = dir.join("x.flac");
    fs::write(&audio, b"fLaC").unwrap();
    ingest(&orbis_db::OrbisDb::open(&db_path).unwrap(), "core-only", audio, "fp");
    assert!(store.load_catalog().0.iter().all(|t| t.id != "core-only"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_hides_offline_volume() {
    let dir = unique_temp_dir("load-offline");
    let store = OrbisStore::open(&dir.join("orbis.sqlite"), dir.clone()).expect("open store");
    let present = dir.join("here.flac");
    fs::write(&present, b"fLaC").unwrap();
    store.save_user_tracks(&[
        catalog_track("gone", "gone", PathBuf::from("/Volumes/OrbisNoSuchDisk/a.flac")),
        catalog_track("here", "here", present),
    ]).unwrap();
    let ids: Vec<String> = store.load_catalog().0.into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["here"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resave_after_analysis_keeps_wave() {
    let dir = unique_temp_dir("resave-wave");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let audio = dir.join("a.flac");
    fs::write(&audio, b"fLaC").unwrap();
    let mut t = catalog_track("a", "a", audio);
    store.save_user_tracks(std::slice::from_ref(&t)).unwrap();
    rusqlite::Connection::open(&db_path).unwrap()
        .execute("UPDATE tracks SET lufs = -14.0, waveform_json = '[1,2,3]' WHERE id = 'a'", []).unwrap();
    t.wave = vec![9, 9];
    store.save_user_tracks(std::slice::from_ref(&t)).unwrap();
    assert_eq!(store.load_catalog().0[0].wave, vec![1, 2, 3]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_shows_relinked_file_once() {
    let dir = unique_temp_dir("load-relinked");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let moved = dir.join("moved.flac");
    fs::write(&moved, b"fLaC").unwrap();
    store.save_user_tracks(&[catalog_track("old", "song", dir.join("gone.flac"))]).unwrap();
    // Relink points the old id at the moved file; a later import saves that file under its own id.
    rusqlite::Connection::open(&db_path).unwrap()
        .execute("UPDATE tracks SET audio_path = ?1 WHERE id = 'old'", [moved.to_string_lossy()]).unwrap();
    store.save_user_tracks(&[catalog_track("new", "song", moved)]).unwrap();
    let ids: Vec<String> = store.load_catalog().0.into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["new"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_falls_back_when_catalog_lags() {
    let dir = unique_temp_dir("load-lag");
    let db_path = dir.join("orbis.sqlite");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let audio: Vec<PathBuf> = (0..2).map(|i| dir.join(format!("{i}.flac"))).collect();
    for p in &audio { fs::write(p, b"fLaC").unwrap(); }
    store.save_user_tracks(&[catalog_track("a", "a", audio[0].clone())]).unwrap();
    let late = serde_json::to_string(&catalog_track("late", "late", audio[1].clone())).unwrap();
    rusqlite::Connection::open(&db_path).unwrap()
        .execute("INSERT INTO user_tracks (id, payload) VALUES ('late', ?1)", [late]).unwrap();
    let ids: Vec<String> = store.load_catalog().0.into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["late", "a"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_after_failed_migration_keeps_lagging_rows() {
    let dir = unique_temp_dir("lag-save");
    let db_path = dir.join("orbis.sqlite");
    let audio: Vec<PathBuf> = (0..2).map(|i| dir.join(format!("{i}.flac"))).collect();
    {
        let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
        for p in &audio { fs::write(p, b"fLaC").unwrap(); }
        // A payload the catalog has not caught up with, as after a failed migration.
        let late = serde_json::to_string(&catalog_track("late", "late", audio[0].clone())).unwrap();
        rusqlite::Connection::open(&db_path).unwrap()
            .execute("INSERT INTO user_tracks (id, payload) VALUES ('late', ?1)", [late]).unwrap();
        store.save_user_tracks(&[catalog_track("new", "new", audio[1].clone())]).unwrap();
    }
    let store = OrbisStore::open(&db_path, dir.clone()).unwrap();
    let ids = |s: &OrbisStore| -> Vec<String> { s.load_catalog().0.into_iter().map(|t| t.id).collect() };
    assert_eq!(ids(&store), ["new", "late"], "payload fallback while the catalog lags");
    store.migrate_catalog().unwrap();
    assert_eq!(ids(&store), ["new", "late"], "same library from the caught-up catalog");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn upgrade_from_pre_catalog_schema() {
    let dir = unique_temp_dir("upgrade");
    let db_path = dir.join("orbis.sqlite");
    {
        let old = rusqlite::Connection::open(&db_path).unwrap();
        old.execute_batch(include_str!("../sql/0001_init.sql")).unwrap();
        old.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql")).unwrap();
        old.execute(
            "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, cluster_key, edition_label, audio_path, search_seq) \
             VALUES ('ingested', 't', 'A', 'B', 'Jazz', 1.0, 44100, 16, 'FLAC', 'k', '', '/x/ingested.flac', 7)",
            [],
        ).unwrap();
        for id in ["ingested", "payload-only"] {
            let payload = serde_json::to_string(&catalog_track(id, id, PathBuf::from(format!("/x/{id}.flac")))).unwrap();
            old.execute("INSERT INTO user_tracks (id, payload) VALUES (?1, ?2)", [id, payload.as_str()]).unwrap();
        }
    }
    OrbisStore::open(&db_path, dir.clone()).expect("open store").migrate_catalog().expect("migrate");
    let raw = rusqlite::Connection::open(&db_path).unwrap();
    let mismatched: i64 = raw
        .query_row("SELECT COUNT(*) FROM user_tracks u LEFT JOIN tracks t ON t.id = u.id WHERE t.scan_order IS NOT u.rowid", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mismatched, 0, "every payload is in the catalog at its rowid");
    let pending = orbis_db::OrbisDb::open(&db_path).unwrap().uningested_track_ids().unwrap();
    assert_eq!(pending, std::collections::HashSet::from(["payload-only".to_string()]));
    let _ = fs::remove_dir_all(&dir);
}
