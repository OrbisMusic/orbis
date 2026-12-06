use super::ingest_pending;
use orbis_db::{IngestTrack, OrbisDb};
use orbis_types::Track;

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: id.into(),
        album: "A".into(),
        artist: "B".into(),
        genre: "Jazz".into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/nonexistent/{id}.flac").into(),
    }
}

#[test]
fn bootstrap_ingests_only_rows_the_core_never_saw() {
    let dir = std::env::temp_dir().join(format!("orbis-control-bootstrap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("orbis.sqlite");
    let db = OrbisDb::open(&path).unwrap();
    let all = [track("ingested"), track("ui-only")];
    ingest_pending(&db, &all);
    assert_eq!(db.track_count().unwrap(), 2, "an empty table ingests everything");
    assert!(db.uningested_track_ids(10).unwrap().is_empty());

    let dir2 = dir.join("second");
    std::fs::create_dir_all(&dir2).unwrap();
    let db = OrbisDb::open(&dir2.join("orbis.sqlite")).unwrap();
    db.store(orbis_types::StoreWrite::UserTracks(all.to_vec())).unwrap();
    db.ingest_batch(vec![IngestTrack {
        track: all[0].clone(),
        label: String::new(),
        fingerprint_blake3: String::new(),
        curation: Default::default(),
        credits: Vec::new(),
        year: None,
        facts: Default::default(),
    }])
    .unwrap();
    assert_eq!(db.uningested_track_ids(10).unwrap(), ["ui-only"]);
    ingest_pending(&db, &all);
    assert!(db.uningested_track_ids(10).unwrap().is_empty(), "the row the core never saw is ingested, page by page");
    let _ = std::fs::remove_dir_all(&dir);
}
