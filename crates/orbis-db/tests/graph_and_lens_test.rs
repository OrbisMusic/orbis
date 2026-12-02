use orbis_db::{IngestTrack, OrbisDb};
use orbis_types::{Credit, CreditRole, CurationState, LensCriteria, LoudnessNormMode, Movement, Track, TrackAnalysis, Work};
use std::fs;
use std::path::PathBuf;
use std::thread;

#[allow(clippy::too_many_arguments)]
fn mk_track(id: &str, album: &str, artist: &str, genre: &str, format: &str, sr: u32, bd: u8, dsd: bool) -> Track {
    Track {
        id: id.into(),
        title: format!("Title {id}"),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 210.0,
        sample_rate: sr,
        bit_depth: bd,
        format: format.into(),
        is_lossy: format == "MP3",
        is_dsd: dsd,
        wave: vec![128; 16],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
    }
}

#[test]
fn writer_actor_handles_concurrent_writes_editions_and_facet_lens_histograms() {
    let dir = std::env::temp_dir().join(format!("orbis-graph-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("graph.sqlite")).expect("open OrbisDb");

    let mut handles = Vec::new();
    for worker in 0..4 {
        let db_c = db.clone();
        handles.push(thread::spawn(move || {
            let item = IngestTrack {
                facts: Default::default(),
                track: mk_track(&format!("conc-{worker}"), "Kind of Blue", "Miles Davis", "Jazz", "FLAC", 96_000, 24, false),
                label: "Columbia".into(),
                fingerprint_blake3: format!("fp-{worker}"),
                curation: CurationState::Favorite,
                credits: vec![Credit { track_id: format!("conc-{worker}"), person: "Teo Macero".into(), role: CreditRole::Producer }],
                year: None,
            };
            db_c.ingest_batch(vec![item]).expect("concurrent ingest");
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    // Add CD + DSD editions of same album plus a low-DR MP3 to verify Facet Lens filtering.
    let seq = db
        .ingest_batch(vec![
            IngestTrack {
                facts: Default::default(),
                track: mk_track("ed-cd", "Kind of Blue (1997 CD)", "Miles Davis", "Jazz", "FLAC", 44_100, 16, false),
                label: "Columbia".into(),
                fingerprint_blake3: "fp-cd".into(),
                curation: CurationState::Standard,
                credits: vec![],
                year: None,
            },
            IngestTrack {
                facts: Default::default(),
                track: mk_track("ed-dsd", "Kind of Blue [DSD64]", "Miles Davis", "Jazz", "DSF", 2_822_400, 1, true),
                label: "MoFi".into(),
                fingerprint_blake3: "fp-dsd".into(),
                curation: CurationState::Standard,
                credits: vec![],
                year: None,
            },
            IngestTrack {
                facts: Default::default(),
                track: mk_track("mp3-loud", "Pop Hit", "Various", "Jazz", "MP3", 44_100, 16, false),
                label: "Indie".into(),
                fingerprint_blake3: "fp-mp3".into(),
                curation: CurationState::Standard,
                credits: vec![],
                year: None,
            },
        ])
        .expect("ingest editions");
    assert!(seq >= 7);

    db.save_analysis(TrackAnalysis {
        track_id: "ed-cd".into(),
        integrated_lufs: -16.0,
        true_peak_dbtp: -1.2,
        loudness_range_lu: 14.5,
        dr_score: Some(13.8),
        waveform_256: vec![100; 256],
        mel_64: vec![0.1; 64],
        bpm: Some(128.0),
        musical_key: Some("A minor".into()),
    })
    .unwrap();
    let measured = orbis_db::OrbisStore::open(&dir.join("graph.sqlite"), dir.clone()).unwrap().load_measured_tempo_key();
    assert_eq!(measured.get("ed-cd"), Some(&(Some(128.0), Some("A minor".to_string()))));
    db.save_analysis(TrackAnalysis {
        track_id: "mp3-loud".into(),
        integrated_lufs: -7.0,
        true_peak_dbtp: 0.0,
        loudness_range_lu: 4.0,
        dr_score: Some(5.2),
        waveform_256: vec![200; 256],
        mel_64: vec![0.2; 64],
        bpm: None,
        musical_key: None,
    })
    .unwrap();

    let editions = db.list_album_editions().expect("list editions");
    let kob: Vec<_> = editions.iter().filter(|e| e.artist == "Miles Davis").collect();
    assert_eq!(kob.len(), 3, "should cluster 3 distinct editions (Hi-Res, CD, DSD)");

    let criteria = LensCriteria {
        include_genres: vec!["Jazz".into()],
        exclude_formats: vec!["MP3".into()],
        min_lra: Some(12.0),
        exclude_hidden: true,
        online_only: true,
        ..Default::default()
    };
    let lens = db.query_lens(&criteria).expect("query lens");
    assert_eq!(lens.total_tracks, 1);
    assert_eq!(lens.track_ids, vec!["ed-cd".to_string()]);
    assert_eq!(lens.formats[0].label, "FLAC");

    // Re-ingesting an already-analyzed track must preserve LUFS/LRA/mel_json (ON CONFLICT DO UPDATE).
    db.ingest_batch(vec![IngestTrack {
        facts: Default::default(),
        track: mk_track("ed-cd", "Kind of Blue (1997 CD)", "Miles Davis", "Jazz", "FLAC", 44_100, 16, false),
        label: "Columbia".into(),
        fingerprint_blake3: "fp-cd".into(),
        curation: CurationState::Standard,
        credits: vec![],
        year: None,
    }])
    .expect("re-ingest analyzed track");
    let lens_after = db.query_lens(&criteria).expect("query lens after re-ingest");
    assert_eq!(lens_after.track_ids, vec!["ed-cd".to_string()], "re-ingest must preserve LRA");
    let embs = db.list_tracks_with_embeddings().unwrap();
    let cd_emb = embs.iter().find(|(id, _, _, _)| id == "ed-cd").expect("ed-cd row");
    assert_eq!(cd_emb.3.len(), 64, "re-ingest must preserve 64-D Mel embedding");

    // Verify EBU R128 loudness normalization (Off / Track / Album) and Classical Works/Credits graph.
    assert_eq!(db.track_loudness_db("ed-cd", LoudnessNormMode::Off), None);
    let trk_gain = db.track_loudness_db("ed-cd", LoudnessNormMode::Track).expect("track gain");
    assert!((trk_gain - (-2.0)).abs() < 0.05, "expected -18 - (-16) = -2 dB, got {trk_gain}");
    let loud_gain = db.track_loudness_db("mp3-loud", LoudnessNormMode::Track).expect("loud gain");
    assert!((loud_gain - (-11.0)).abs() < 0.05, "expected -18 - (-7) = -11 dB, got {loud_gain}");
    let alb_gain = db.track_loudness_db("ed-cd", LoudnessNormMode::Album).expect("album gain");
    assert!((alb_gain - (-2.0)).abs() < 0.05);

    db.save_work(
        Work { id: "w-beeth-5".into(), title: "Symphony No. 5".into(), composer: "Beethoven".into(), catalog_no: Some("Op. 67".into()) },
        vec![Movement { work_id: "w-beeth-5".into(), index: 1, title: "Allegro con brio".into(), track_id: "conc-0".into() }],
    )
    .unwrap();
    let graph = db.album_graph(&["conc-0".into()]).unwrap();
    assert_eq!(graph.works.len(), 1);
    assert_eq!(graph.works[0].1.len(), 1);
    assert!(graph.credits.iter().any(|c| c.person == "Teo Macero"));

    // Verify Dynamic Range average, Dynamic Bookmarks, Custom User Tags (+Tag/-Tag), Credit Lens, and Per-Device Profiles.
    let cd_ed = editions.iter().find(|e| e.track_ids.contains(&"ed-cd".to_string())).unwrap();
    assert!(cd_ed.avg_dr.is_some_and(|v| (v - 13.8).abs() < 0.1));

    db.set_track_tag("ed-cd", "Late Night", true).unwrap();
    db.set_track_tag("mp3-loud", "Workout", true).unwrap();
    let tags = db.list_user_tags().unwrap();
    assert_eq!(tags.len(), 2);
    let tagged = db
        .query_lens(&LensCriteria {
            include_tags: vec!["late night".into()],
            exclude_tags: vec!["workout".into()],
            exclude_hidden: true,
            online_only: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(tagged.track_ids, vec!["ed-cd".to_string()]);

    let by_credit =
        db.query_lens(&LensCriteria { credit_person: Some("teo macero".into()), exclude_hidden: true, online_only: true, ..Default::default() }).unwrap();
    assert_eq!(by_credit.total_tracks, 4);
    // A name only known as the track artist (e.g. a dossier credit) still resolves.
    let by_artist =
        db.query_lens(&LensCriteria { credit_person: Some("VARIOUS".into()), exclude_hidden: true, online_only: true, ..Default::default() }).unwrap();
    assert_eq!(by_artist.track_ids, vec!["mp3-loud".to_string()]);

    let bm = db.save_lens_bookmark("Audiophile Jazz", criteria.clone()).unwrap();
    assert_eq!(db.list_lens_bookmarks().unwrap().len(), 1);
    db.delete_lens_bookmark(&bm.id).unwrap();
    assert!(db.list_lens_bookmarks().unwrap().is_empty());

    let dev_prof = orbis_types::DeviceAudioProfile {
        device_name: "Chord Mojo 2".into(),
        exclusive_hog: true,
        resync_delay_ms: 150,
        volume_mode: orbis_types::VolumeMode::Fixed,
        dsp: Some(orbis_types::DspConfig::default()),
        volume: Some(40),
    };
    db.save_device_profile(dev_prof.clone()).unwrap();
    assert_eq!(db.get_device_profile("chord mojo 2").unwrap(), Some(dev_prof));

    let _ = fs::remove_dir_all(&dir);
}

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
    let ingest = |fp: &str, credits: Vec<Credit>| {
        db.ingest_batch(vec![IngestTrack {
            facts: Default::default(),
            track: tr.clone(),
            label: String::new(),
            fingerprint_blake3: fp.into(),
            curation: CurationState::Standard,
            credits,
            year: None,
        }])
        .expect("ingest");
    };

    ingest("fp-1", vec![credit("Wrong Composer", CreditRole::Composer)]);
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
    ingest("fp-1", vec![credit("Right Composer", CreditRole::Composer)]);
    let people: Vec<String> = db.album_graph(&["rt".into()]).unwrap().credits.into_iter().map(|c| c.person).collect();
    assert!(people.contains(&"Right Composer".to_string()), "{people:?}");
    assert!(people.contains(&"Hand Entered".to_string()), "{people:?}");
    assert!(!people.contains(&"Wrong Composer".to_string()), "{people:?}");
    assert!(db.track_loudness_db("rt", LoudnessNormMode::Track).is_some(), "unchanged file keeps its analysis");

    assert!(db.settled_analysis_ids(64).unwrap().contains("rt") && db.settled_analysis_ids(83).unwrap().is_empty());

    // A failed analysis is settled (not re-enqueued at boot) until the file content changes.
    db.mark_analysis_failed("rt").unwrap();
    assert!(db.settled_analysis_ids(83).unwrap().contains("rt"));
    assert_eq!(db.analysis_count().unwrap(), 1);

    // File replaced (new fingerprint): stale loudness must not drive gain any more.
    ingest("fp-2", vec![credit("Right Composer", CreditRole::Composer)]);
    assert_eq!(db.track_loudness_db("rt", LoudnessNormMode::Track), None);
    assert!(db.settled_analysis_ids(83).unwrap().is_empty() && db.analysis_count().unwrap() == 0);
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
