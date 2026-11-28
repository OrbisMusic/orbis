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
            Credit {
                track_id: "rach-2".into(),
                person: "Valery Gergiev".into(),
                role: CreditRole::Conductor,
            },
            Credit {
                track_id: "rach-2".into(),
                person: "James Mallinson".into(),
                role: CreditRole::Producer,
            },
        ],
    }])
    .unwrap();
    db.save_work(
        Work {
            id: "work-op27".into(),
            title: "Symphony No. 2".into(),
            composer: "Sergei Rachmaninoff".into(),
            catalog_no: Some("Op. 27".into()),
        },
        vec![Movement {
            work_id: "work-op27".into(),
            index: 1,
            title: "Largo - Allegro moderato".into(),
            track_id: "rach-2".into(),
        }],
    )
    .unwrap();

    let idx_dir = dir.join("tantivy");
    let index = SearchIndex::open(&idx_dir).expect("open tantivy");
    assert_eq!(index.synced_seq(), 0);
    let synced = index.sync_from_db(&db).expect("sync outbox");
    assert!(synced >= 2);

    // Typo-tolerant query: "rachmaninof symphny 2" — track doc must NOT be deleted by its credits!
    let hits = index
        .unified_search("rachmaninof symphny 2", 10)
        .expect("fuzzy query");
    assert!(!hits.is_empty(), "fuzzy search should match typos");
    assert!(
        hits.iter()
            .any(|h| h.kind == SearchHitKind::Track && h.id == "rach-2"),
        "track doc must remain searchable alongside credits"
    );
    let credit_hits = index.unified_search("gergiev", 10).expect("credit query");
    assert!(
        credit_hits
            .iter()
            .any(|h| h.kind == SearchHitKind::Credit && h.id == "rach-2"),
        "credit doc must remain searchable"
    );

    // Simulate crash where SQLite has newer rows than Tantivy's search_seq.txt.
    db.save_work(
        Work {
            id: "work-goldberg".into(),
            title: "Goldberg Variations".into(),
            composer: "Johann Sebastian Bach".into(),
            catalog_no: Some("BWV 988".into()),
        },
        vec![],
    )
    .unwrap();
    let reopened = SearchIndex::open(&idx_dir).expect("reopen tantivy");
    assert!(db.max_search_seq().unwrap() > reopened.synced_seq());
    reopened.sync_from_db(&db).expect("crash recovery replay");
    let bach = reopened
        .unified_search("goldbrg variatons", 5)
        .expect("search recovered work");
    assert!(bach.iter().any(|h| h.id == "work-goldberg"));

    let _ = fs::remove_dir_all(&dir);
}
