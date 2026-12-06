use super::*;

#[test]
fn multi_value_genres_filter_with_and_and_query_terms_and_together() {
    let dir = std::env::temp_dir().join(format!("orbis-multigenre-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("g.sqlite")).expect("open OrbisDb");
    let item = |id: &str, album: &str, artist: &str, genre: &str| IngestTrack {
        facts: Default::default(),
        track: mk_track(id, album, artist, genre, "FLAC", 44_100, 16, false),
        label: String::new(),
        fingerprint_blake3: format!("fp-{id}"),
        curation: CurationState::Standard,
        credits: vec![],
        year: match id {
            "bossa" => Some(1964),
            "kob" => Some(1959),
            _ => None,
        },
    };
    db.ingest_batch(vec![
        item("bossa", "Getz/Gilberto", "Stan Getz", "Jazz; Bossa Nova"),
        item("kob", "Kind of Blue", "Miles Davis", "Jazz"),
        item("rock", "Kind of Rock", "Someone", "Rock"),
    ])
    .expect("ingest");
    let ids = |c: LensCriteria| {
        let mut v = db.query_lens(&LensCriteria { online_only: false, ..c }).expect("lens").track_ids;
        v.sort();
        v
    };
    assert_eq!(ids(LensCriteria { include_genres: vec!["jazz".into()], ..Default::default() }), ["bossa", "kob"]);
    assert_eq!(ids(LensCriteria { include_genres: vec!["Jazz".into(), "Bossa Nova".into()], ..Default::default() }), ["bossa"], "genres AND");
    assert_eq!(ids(LensCriteria { exclude_genres: vec!["Bossa Nova".into()], ..Default::default() }), ["kob", "rock"]);
    assert_eq!(ids(LensCriteria { query: Some("miles kind".into()), ..Default::default() }), ["kob"], "terms AND");
    assert_eq!(ids(LensCriteria { min_year: Some(1955), max_year: Some(1960), ..Default::default() }), ["kob"], "year range");
    assert_eq!(ids(LensCriteria { min_year: Some(1960), ..Default::default() }), ["bossa"], "unknown year never matches a year filter");

    for (id, bpm, key) in [("bossa", 132.0, "A minor"), ("kob", 94.0, "D minor")] {
        db.save_analysis(orbis_types::TrackAnalysis {
            track_id: id.into(),
            integrated_lufs: -16.0,
            true_peak_dbtp: -1.0,
            loudness_range_lu: 8.0,
            dr_score: None,
            waveform_256: vec![],
            mel_64: vec![],
            bpm: Some(bpm),
            musical_key: Some(key.into()),
        })
        .expect("analysis");
    }
    assert_eq!(ids(LensCriteria { min_bpm: Some(90.0), max_bpm: Some(100.0), ..Default::default() }), ["kob"], "bpm range");
    assert_eq!(ids(LensCriteria { keys: vec!["a MINOR".into(), "C major".into()], ..Default::default() }), ["bossa"], "keys match any, case-insensitive");
    assert_eq!(ids(LensCriteria { keys: vec!["Am".into(), "Ebm".into()], ..Default::default() }), ["bossa"], "short and flat spellings normalize");
    assert_eq!(ids(LensCriteria { min_bpm: Some(1.0), ..Default::default() }), ["bossa", "kob"], "unanalysed never matches a bpm filter");
    let keyed = db.query_lens(&LensCriteria { online_only: false, ..Default::default() }).expect("lens").keys;
    assert_eq!(keyed.len(), 2, "key facet counts measured keys only");

    let all = db.query_lens(&LensCriteria { online_only: false, ..Default::default() }).expect("lens");
    let count = |g: &str| all.genres.iter().find(|b| b.label == g).map(|b| b.count);
    assert_eq!((count("Jazz"), count("Bossa Nova"), count("Rock")), (Some(2), Some(1), Some(1)), "each genre counted");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reingest_replaces_tag_credits_keeps_manual_ones_and_drops_stale_loudness() {
    let dir = std::env::temp_dir().join(format!("orbis-reingest-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("graph.sqlite")).expect("open OrbisDb");
    let tr = mk_track("rt", "Album", "Artist", "Classical", "FLAC", 96_000, 24, false);
    let credit = |person: &str, role| Credit { track_id: "rt".into(), person: person.into(), role };
    let ingest = |fp: &str, extra_secs: f64, credits: Vec<Credit>| {
        db.ingest_batch(vec![IngestTrack {
            facts: Default::default(),
            track: Track { duration: tr.duration + extra_secs, ..tr.clone() },
            label: String::new(),
            fingerprint_blake3: fp.into(),
            curation: CurationState::Standard,
            credits,
            year: None,
        }])
        .expect("ingest");
    };

    ingest("fp-1", 0.0, vec![credit("Wrong Composer", CreditRole::Composer)]);
    db.save_credits_batch(vec![credit("Hand Entered", CreditRole::Conductor)]).unwrap();
    db.save_analysis(TrackAnalysis {
        track_id: "rt".into(),
        integrated_lufs: -20.0,
        true_peak_dbtp: -3.0,
        loudness_range_lu: 9.0,
        dr_score: Some(12.0),
        waveform_256: vec![1; 256],
        mel_64: vec![0.1; 64],
        bpm: None,
        musical_key: None,
    })
    .unwrap();

    // Same file content, fixed COMPOSER tag: old tag credit gone, manual credit and analysis kept.
    ingest("fp-1", 0.0, vec![credit("Right Composer", CreditRole::Composer)]);
    let people: Vec<String> = db.album_graph(&["rt".into()]).unwrap().credits.into_iter().map(|c| c.person).collect();
    assert!(people.contains(&"Right Composer".to_string()), "{people:?}");
    assert!(people.contains(&"Hand Entered".to_string()), "{people:?}");
    assert!(!people.contains(&"Wrong Composer".to_string()), "{people:?}");
    assert!(db.track_loudness_db("rt", LoudnessNormMode::Track).is_some(), "unchanged file keeps its analysis");

    assert!(db.settled_analysis_ids(64).unwrap().contains("rt") && db.settled_analysis_ids(83).unwrap().is_empty());

    // A failed analysis is settled (not re-enqueued at boot) until the file content changes.
    db.mark_analysis_failed("rt").unwrap();
    assert!(db.settled_analysis_ids(83).unwrap().contains("rt"));

    // File replaced (new fingerprint and another length): stale loudness must not drive gain any more.
    ingest("fp-2", 30.0, vec![credit("Right Composer", CreditRole::Composer)]);
    assert_eq!(db.track_loudness_db("rt", LoudnessNormMode::Track), None);
    assert!(db.settled_analysis_ids(83).unwrap().is_empty());
    assert!(db.has_tracks().unwrap());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn movements_migrate_off_work_idx_key_and_keep_every_recording() {
    let dir = std::env::temp_dir().join(format!("orbis-movements-mig-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("graph.sqlite");
    {
        // Pre-v4 layout: one row per (work_id, idx).
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE movements (work_id TEXT NOT NULL, idx INTEGER NOT NULL, title TEXT NOT NULL, track_id TEXT NOT NULL, PRIMARY KEY (work_id, idx)); \
             INSERT INTO movements VALUES ('w9', 1, 'Allegro', 'karajan-1');",
        )
        .unwrap();
    }
    let db = OrbisDb::open(&path).expect("open migrates");
    drop(db);
    let db = OrbisDb::open(&path).expect("reopen is a no-op");
    let work = Work { id: "w9".into(), title: "Symphony No. 9".into(), composer: "Beethoven".into(), catalog_no: None };
    let mv = |track: &str| Movement { work_id: "w9".into(), index: 1, title: "Allegro".into(), track_id: track.into() };
    db.save_work(work, vec![mv("bernstein-1")]).unwrap();

    let graph = db.album_graph(&["karajan-1".into(), "bernstein-1".into()]).unwrap();
    let tracks: Vec<String> = graph.works.iter().flat_map(|(_, mvs)| mvs.iter().map(|m| m.track_id.clone())).collect();
    assert!(tracks.contains(&"karajan-1".to_string()) && tracks.contains(&"bernstein-1".to_string()), "{tracks:?}");

    let conn = rusqlite::Connection::open(&path).unwrap();
    let pk: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('movements') WHERE pk > 0 ORDER BY pk")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(pk, ["work_id", "track_id"]);
    let has_index: bool = conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'idx_movements_track'", [], |r| r.get::<_, i64>(0)).unwrap() > 0;
    assert!(has_index);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn albums_starting_with_a_bracket_get_distinct_cluster_keys() {
    let story = mk_track("s", "(What's the Story) Morning Glory?", "Oasis", "Rock", "FLAC", 44_100, 16, false);
    let pulse = mk_track("p", "(Pulse)", "Oasis", "Rock", "FLAC", 44_100, 16, false);
    assert_ne!(story.cluster_key(), pulse.cluster_key());
    let remaster = mk_track("r", "Definitely Maybe (Remastered)", "Oasis", "Rock", "FLAC", 44_100, 16, false);
    assert_eq!(remaster.cluster_key(), "oasis::definitelymaybe");
}

#[test]
fn tag_facts_are_stored_and_replaced_on_retag() {
    let dir = std::env::temp_dir().join(format!("orbis-tagfacts-db-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("f.sqlite");
    let db = OrbisDb::open(&db_path).expect("open OrbisDb");
    let uuid = "f5093c06-23e3-404f-aeaa-40f72885ee3a";
    let item = |facts: orbis_types::TagFacts| IngestTrack {
        track: mk_track("kob", "Kind of Blue", "Miles Davis", "Jazz", "FLAC", 44_100, 16, false),
        label: String::new(),
        fingerprint_blake3: "fp".into(),
        curation: CurationState::Standard,
        credits: vec![],
        year: Some(1959),
        facts,
    };
    db.ingest_batch(vec![item(orbis_types::TagFacts { mb_release: Some(uuid.into()), total_tracks: Some(5), ..Default::default() })]).expect("ingest");
    let store = orbis_db::OrbisStore::open(&db_path, dir.clone()).expect("store");
    let got = store.load_tag_facts(&["kob".to_string(), "missing".to_string()]);
    assert_eq!(got["kob"].mb_release.as_deref(), Some(uuid));
    assert_eq!(got["kob"].total_tracks, Some(5));
    assert!(!got.contains_key("missing"));

    db.ingest_batch(vec![item(orbis_types::TagFacts::default())]).expect("re-ingest");
    let got = store.load_tag_facts(&["kob".to_string()]);
    assert_eq!(got.get("kob").and_then(|f| f.mb_release.clone()), None, "a retag removes stale IDs");
    let _ = fs::remove_dir_all(&dir);
}
