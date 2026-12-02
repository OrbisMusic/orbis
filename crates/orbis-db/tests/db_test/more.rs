use super::*;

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
        id: id.into(),
        title: title.into(),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 61.5,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "flac".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![7, 8, 9],
        cover_path: None,
        audio_path: audio,
    }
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
    store.save_user_tracks(&[catalog_track("gone", "gone", PathBuf::from("/Volumes/OrbisNoSuchDisk/a.flac")), catalog_track("here", "here", present)]).unwrap();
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
    rusqlite::Connection::open(&db_path).unwrap().execute("UPDATE tracks SET lufs = -14.0, waveform_json = '[1,2,3]' WHERE id = 'a'", []).unwrap();
    t.wave = vec![9, 9];
    store.save_user_tracks(std::slice::from_ref(&t)).unwrap();
    assert_eq!(store.waveform("a"), Some((vec![1, 2, 3], true)));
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
    rusqlite::Connection::open(&db_path).unwrap().execute("UPDATE tracks SET audio_path = ?1 WHERE id = 'old'", [moved.to_string_lossy()]).unwrap();
    store.save_user_tracks(&[catalog_track("new", "song", moved)]).unwrap();
    let ids: Vec<String> = store.load_catalog().0.into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["new"]);
    let _ = fs::remove_dir_all(&dir);
}
