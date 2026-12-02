use super::tracks_needing_ingest;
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
    let ids = |v: Vec<Track>| v.into_iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(ids(tracks_needing_ingest(&db, &all)), ["ingested", "ui-only"], "an empty table ingests everything");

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
    assert_eq!(ids(tracks_needing_ingest(&db, &all)), ["ui-only"]);
    let _ = std::fs::remove_dir_all(&dir);
}
