use super::*;

#[test]
fn lens_text_query_uses_index_prefixes_and_keeps_other_filters() {
    let dir = std::env::temp_dir().join(format!("orbis-lens-idx-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let mk = |id: &str, title: &str, artist: &str, format: &str| IngestTrack {
        facts: Default::default(),
        track: Track {
            id: id.into(),
            title: title.into(),
            album: "Kind of Blue".into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: 300.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: format.into(),
            is_lossy: format == "MP3",
            is_dsd: false,
            wave: vec![80; 16],
            cover_path: None,
            audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
        },
        label: "Columbia".into(),
        fingerprint_blake3: format!("fp-{id}"),
        curation: CurationState::Standard,
        credits: vec![],
        year: None,
    };
    db.ingest_batch(vec![mk("a", "So What", "Miles Davis", "FLAC"), mk("b", "Blue in Green", "Miles Davis", "MP3"), mk("c", "Người Lạ Ơi", "Karik", "FLAC")])
        .unwrap();
    let index = SearchIndex::open(&dir.join("tantivy")).expect("open tantivy");
    index.sync_from_db(&db).expect("sync");

    let ids = |q: &str| {
        let mut v = index.track_ids_matching(q).unwrap().unwrap();
        v.sort();
        v
    };
    assert_eq!(ids("mil kin"), ["a", "b"], "every word is a prefix match, AND across words");
    assert_eq!(ids("nguoi la"), ["c"], "accent-folded");
    assert!(ids("zzz").is_empty());
    assert!(index.track_ids_matching("  ").unwrap().is_none());

    let criteria = orbis_types::LensCriteria { query: Some("miles".into()), exclude_formats: vec!["MP3".into()], online_only: false, ..Default::default() };
    let lens = db.query_lens_in(&criteria, &ids("miles")).unwrap();
    assert_eq!(lens.track_ids, ["a"], "index hits still pass through SQL facet filters");
    assert_eq!(lens.total_tracks, 1);
    // Over 5000 ids switches from primary-key lookups to a hash filter over the scan; same answer.
    let mut many: Vec<String> = (0..5_001).map(|i| format!("missing-{i}")).collect();
    many.extend(ids("miles"));
    let lens = db.query_lens_in(&criteria, &many).unwrap();
    assert_eq!((lens.track_ids, lens.total_tracks), (vec!["a".to_string()], 1));
    let _ = fs::remove_dir_all(&dir);
}

fn plain_track(id: &str, title: &str, path: PathBuf) -> IngestTrack {
    IngestTrack {
        facts: Default::default(),
        track: Track {
            id: id.into(),
            title: title.into(),
            album: "Album".into(),
            artist: "Artist".into(),
            genre: "Jazz".into(),
            duration: 60.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: path,
        },
        label: "".into(),
        fingerprint_blake3: "".into(),
        curation: CurationState::Standard,
        credits: vec![Credit { track_id: id.into(), person: "Bill Evans".into(), role: CreditRole::Soloist }],
        year: None,
    }
}

#[test]
fn empty_index_left_by_crash_before_first_sync_is_refilled() {
    let dir = std::env::temp_dir().join(format!("orbis-search-crash-empty-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    db.ingest_batch(vec![plain_track("t1", "Peace Piece", PathBuf::from("/tmp/t1.flac"))]).unwrap();
    let idx_dir = dir.join("tantivy");
    SearchIndex::open(&idx_dir).unwrap().sync_from_db(&db).unwrap();
    assert_eq!(db.fetch_outbox_since(0).unwrap().len(), 0, "sync prunes the outbox");

    // Index folder wiped, recreated by open(), then the app dies before the first sync.
    fs::remove_dir_all(&idx_dir).unwrap();
    drop(SearchIndex::open(&idx_dir).unwrap());
    assert!(idx_dir.join("meta.json").exists());

    let reopened = SearchIndex::open(&idx_dir).unwrap();
    reopened.sync_from_db(&db).unwrap();
    assert!(reopened.unified_search("peace piece", 5).unwrap().iter().any(|h| h.kind == SearchHitKind::Track), "index stayed empty");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn removed_tracks_leave_db_and_index_but_offline_and_present_files_stay() {
    let dir = std::env::temp_dir().join(format!("orbis-search-remove-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (gone, kept) = (dir.join("gone.flac"), dir.join("kept.flac"));
    fs::write(&gone, b"x").unwrap();
    fs::write(&kept, b"x").unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    db.ingest_batch(vec![
        plain_track("gone", "Peace Piece", gone.clone()),
        plain_track("kept", "Waltz Debby", kept),
        plain_track("nas", "Blue In Green", PathBuf::from("/Volumes/OrbisNoSuchVolume/x.flac")),
    ])
    .unwrap();
    let index = SearchIndex::open(&dir.join("tantivy")).unwrap();
    index.sync_from_db(&db).unwrap();

    fs::remove_file(&gone).unwrap();
    let removed = db.remove_tracks(vec!["gone".into(), "kept".into(), "nas".into()]).unwrap();
    assert_eq!(removed, 1, "only the deleted file on a mounted volume goes");
    let ids: Vec<String> = db.orbit_candidates("kept", &[], orbis_db::ORBIT_CANDIDATES).unwrap().into_iter().map(|r| r.0).collect();
    assert!(!ids.contains(&"gone".to_string()) && ids.contains(&"kept".to_string()) && ids.contains(&"nas".to_string()), "{ids:?}");
    assert!(db.album_graph(&["gone".into()]).unwrap().credits.is_empty(), "credits of removed track stay");

    index.sync_from_db(&db).unwrap();
    let hits = index.unified_search("peace piece", 5).unwrap();
    assert!(!hits.iter().any(|h| h.id == "gone"), "removed track still indexed: {hits:?}");
    assert!(index.unified_search("waltz debby", 5).unwrap().iter().any(|h| h.id == "kept"));
    assert!(index.unified_search("blue green", 5).unwrap().iter().any(|h| h.id == "nas"));

    assert_eq!(db.forget_tracks(vec!["kept".into()]).unwrap(), 1, "forget drops a track whose file still exists");
    index.sync_from_db(&db).unwrap();
    assert!(!index.unified_search("waltz debby", 5).unwrap().iter().any(|h| h.id == "kept"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reset_for_restore_clears_index_and_refills_on_next_sync() {
    let dir = std::env::temp_dir().join(format!("orbis-search-reset-restore-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    db.ingest_batch(vec![plain_track("t1", "Peace Piece", PathBuf::from("/tmp/t1.flac"))]).unwrap();
    let index = SearchIndex::open(&dir.join("tantivy")).unwrap();
    index.sync_from_db(&db).unwrap();
    assert!(!index.unified_search("peace piece", 5).unwrap().is_empty());
    assert!(index.synced_seq() > 0);

    index.reset_for_restore().unwrap();
    assert_eq!(index.synced_seq(), 0);
    assert!(index.unified_search("peace piece", 5).unwrap().is_empty());

    index.sync_from_db(&db).unwrap();
    assert!(index.unified_search("peace piece", 5).unwrap().iter().any(|h| h.id == "t1"));
    let _ = fs::remove_dir_all(&dir);
}
