use orbis_db::{IngestTrack, OrbisDb};
use orbis_search::SearchIndex;
use orbis_types::{Credit, CreditRole, CurationState, Movement, SearchHitKind, Track, Work};
use std::fs;
use std::path::PathBuf;

#[test]
fn fuzzy_search_handles_typos_and_recovers_from_crash_outbox() {
    let dir = std::env::temp_dir().join(format!("orbis-search-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let track = Track {
        id: "rach-2".into(),
        title: "Symphony No. 2 in E minor, Op. 27".into(),
        album: "Rachmaninoff Symphonies".into(),
        artist: "Sergei Rachmaninoff".into(),
        genre: "Classical".into(),
        duration: 600.0,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![80; 16],
        cover_path: None,
        audio_path: PathBuf::from("/tmp/rach2.flac"),
    };
    db.ingest_batch(vec![IngestTrack {
        track,
        label: "LSO Live".into(),
        fingerprint_blake3: "fp-rach".into(),
        curation: CurationState::Favorite,
        credits: vec![
            Credit { track_id: "rach-2".into(), person: "Valery Gergiev".into(), role: CreditRole::Conductor },
            Credit { track_id: "rach-2".into(), person: "James Mallinson".into(), role: CreditRole::Producer },
        ], year: None,
    }]).unwrap();
    db.save_work(
        Work { id: "work-op27".into(), title: "Symphony No. 2".into(), composer: "Sergei Rachmaninoff".into(), catalog_no: Some("Op. 27".into()) },
        vec![Movement { work_id: "work-op27".into(), index: 1, title: "Largo - Allegro moderato".into(), track_id: "rach-2".into() }],
    ).unwrap();

    let idx_dir = dir.join("tantivy");
    let index = SearchIndex::open(&idx_dir).expect("open tantivy");
    assert_eq!(index.synced_seq(), 0);
    let synced = index.sync_from_db(&db).expect("sync outbox");
    assert!(synced >= 2);

    // Typo-tolerant query: "rachmaninof symphny 2" — track doc must NOT be deleted by its credits!
    let hits = index.unified_search("rachmaninof symphny 2", 10).expect("fuzzy query");
    assert!(!hits.is_empty(), "fuzzy search should match typos");
    assert!(hits.iter().any(|h| h.kind == SearchHitKind::Track && h.id == "rach-2"), "track doc must remain searchable alongside credits");
    let credit_hits = index.unified_search("gergiev", 10).expect("credit query");
    assert!(credit_hits.iter().any(|h| h.kind == SearchHitKind::Credit && h.id == "rach-2"), "credit doc must remain searchable");

    // Simulate crash where SQLite has newer rows than Tantivy's search_seq.txt.
    db.save_work(
        Work { id: "work-goldberg".into(), title: "Goldberg Variations".into(), composer: "Johann Sebastian Bach".into(), catalog_no: Some("BWV 988".into()) },
        vec![],
    ).unwrap();
    let reopened = SearchIndex::open(&idx_dir).expect("reopen tantivy");
    assert!(db.max_search_seq().unwrap() > reopened.synced_seq());
    reopened.sync_from_db(&db).expect("crash recovery replay");
    let bach = reopened.unified_search("goldbrg variatons", 5).expect("search recovered work");
    assert!(bach.iter().any(|h| h.id == "work-goldberg"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn recreated_index_reenqueues_all_tracks_after_outbox_prune() {
    let dir = std::env::temp_dir().join(format!("orbis-search-rebuild-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let mk = |id: &str, title: &str| IngestTrack {
        track: Track {
            id: id.into(), title: title.into(), album: "Album".into(), artist: "Artist".into(), genre: "Jazz".into(),
            duration: 60.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false,
            wave: vec![], cover_path: None, audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
        },
        label: "".into(), fingerprint_blake3: "".into(), curation: CurationState::Standard,
        credits: vec![Credit { track_id: id.into(), person: "Bill Evans".into(), role: CreditRole::Soloist }], year: None,
    };
    db.ingest_batch(vec![mk("t1", "Peace Piece"), mk("t2", "Waltz Debby")]).unwrap();
    let idx_dir = dir.join("tantivy");
    SearchIndex::open(&idx_dir).unwrap().sync_from_db(&db).unwrap();
    assert_eq!(db.fetch_outbox_since(0).unwrap().len(), 0, "sync prunes the outbox");

    // Corrupt the index so open() must wipe and recreate it.
    fs::write(idx_dir.join("meta.json"), b"{not json").unwrap();
    let rebuilt = SearchIndex::open(&idx_dir).expect("recreate corrupt index");
    rebuilt.sync_from_db(&db).unwrap();
    for q in ["peace piece", "waltz debby"] {
        assert!(rebuilt.unified_search(q, 5).unwrap().iter().any(|h| h.kind == SearchHitKind::Track), "{q} lost after rebuild");
    }
    assert!(rebuilt.unified_search("bill evans", 5).unwrap().iter().any(|h| h.kind == SearchHitKind::Credit));
    // Every word must match: no track has both "peace" and "waltz".
    assert!(rebuilt.unified_search("peace waltz", 5).unwrap().iter().all(|h| h.kind != SearchHitKind::Track));
    drop(rebuilt);

    // Whole index folder deleted (seq file gone too): tracks must still come back.
    fs::remove_dir_all(&idx_dir).unwrap();
    let fresh = SearchIndex::open(&idx_dir).expect("open fresh index");
    fresh.sync_from_db(&db).unwrap();
    assert!(fresh.unified_search("peace piece", 5).unwrap().iter().any(|h| h.kind == SearchHitKind::Track), "lost after folder wipe");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn slash_names_match_and_reingest_drops_stale_credit_docs() {
    let dir = std::env::temp_dir().join(format!("orbis-search-reingest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let track = Track {
        id: "hb".into(), title: "Highway to Hell".into(), album: "Highway to Hell".into(), artist: "AC/DC".into(),
        genre: "Rock".into(), duration: 208.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(),
        is_lossy: false, is_dsd: false, wave: vec![], cover_path: None, audio_path: PathBuf::from("/tmp/hb.flac"),
    };
    let ingest = |person: &str| {
        db.ingest_batch(vec![IngestTrack {
            track: track.clone(), label: String::new(), fingerprint_blake3: "fp-hb".into(), curation: CurationState::Standard,
            credits: vec![Credit { track_id: "hb".into(), person: person.into(), role: CreditRole::Producer }], year: None,
        }]).unwrap();
    };
    let index = SearchIndex::open(&dir.join("tantivy")).expect("open tantivy");

    ingest("Mutt Lange");
    index.sync_from_db(&db).expect("sync");
    let hits = index.unified_search("AC/DC", 10).expect("slash query");
    assert!(hits.iter().any(|h| h.kind == SearchHitKind::Track && h.id == "hb"), "{hits:?}");

    ingest("Eddie Kramer");
    index.sync_from_db(&db).expect("sync");
    let stale = index.unified_search("Mutt Lange", 10).expect("stale query");
    assert!(!stale.iter().any(|h| h.kind == SearchHitKind::Credit), "old producer still indexed: {stale:?}");
    let fresh = index.unified_search("Eddie Kramer", 10).expect("fresh query");
    assert!(fresh.iter().any(|h| h.kind == SearchHitKind::Credit && h.id == "hb"), "{fresh:?}");
    assert!(index.unified_search("highway", 10).unwrap().iter().any(|h| h.kind == SearchHitKind::Track), "track doc survives credit_clear");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vietnamese_search_ignores_diacritics_both_ways() {
    let dir = std::env::temp_dir().join(format!("orbis-search-vi-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let mk = |id: &str, title: &str, artist: &str| IngestTrack {
        track: Track {
            id: id.into(), title: title.into(), album: "Album".into(), artist: artist.into(), genre: "V-Pop".into(),
            duration: 200.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false,
            wave: vec![1; 4], cover_path: None, audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
        },
        label: String::new(),
        fingerprint_blake3: format!("fp-{id}"),
        curation: CurationState::Favorite,
        credits: vec![],
        year: None,
    };
    db.ingest_batch(vec![
        mk("vi-1", "Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP"),
        // NFD tag, as written from macOS filenames.
        mk("vi-2", "Bài Này Chill Phết", "\u{110}en Va\u{302}u"),
    ]).unwrap();
    let index = SearchIndex::open(&dir.join("tantivy")).expect("open tantivy");
    index.sync_from_db(&db).expect("sync");

    let has = |q: &str, id: &str| index.unified_search(q, 10).unwrap().iter().any(|h| h.id == id);
    for q in ["son tung", "Sơn Tùng", "SON TUNG", "chung ta cua hien tai", "hiện tại"] {
        assert!(has(q, "vi-1"), "query {q:?} should find vi-1");
    }
    for q in ["den vau", "Đen Vâu", "bai nay chill phet"] {
        assert!(has(q, "vi-2"), "query {q:?} should find NFD-tagged vi-2");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lens_text_query_uses_index_prefixes_and_keeps_other_filters() {
    let dir = std::env::temp_dir().join(format!("orbis-lens-idx-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open db");
    let mk = |id: &str, title: &str, artist: &str, format: &str| IngestTrack {
        track: Track {
            id: id.into(), title: title.into(), album: "Kind of Blue".into(), artist: artist.into(), genre: "Jazz".into(),
            duration: 300.0, sample_rate: 44_100, bit_depth: 16, format: format.into(), is_lossy: format == "MP3", is_dsd: false,
            wave: vec![80; 16], cover_path: None, audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
        },
        label: "Columbia".into(), fingerprint_blake3: format!("fp-{id}"), curation: CurationState::Standard, credits: vec![], year: None,
    };
    db.ingest_batch(vec![
        mk("a", "So What", "Miles Davis", "FLAC"),
        mk("b", "Blue in Green", "Miles Davis", "MP3"),
        mk("c", "Người Lạ Ơi", "Karik", "FLAC"),
    ]).unwrap();
    let index = SearchIndex::open(&dir.join("tantivy")).expect("open tantivy");
    index.sync_from_db(&db).expect("sync");

    let ids = |q: &str| { let mut v = index.track_ids_matching(q).unwrap().unwrap(); v.sort(); v };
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
