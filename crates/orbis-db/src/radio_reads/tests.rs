use super::{DECADE_SQL, pool_sql};
use orbis_types::{StoreWrite, Track};
use rusqlite::params;

fn track(i: usize) -> Track {
    Track {
        id: format!("t{i}"),
        title: format!("Song {i}"),
        album: String::new(),
        artist: format!("a{}", i % 7),
        genre: ["Jazz", "Rock", "Pop"][i % 3].into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/x/{i}.flac").into(),
    }
}

#[test]
fn candidates_never_exceed_the_cap() {
    let dir = std::env::temp_dir().join(format!("orbis-db-radio-reads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, ..) = crate::testing::open(&dir, "orbis.sqlite");
    assert!(db.radio_candidates("t4", 0, 50).unwrap().is_empty(), "empty catalog");
    assert!(db.orbit_candidates("t4", &[], 50).unwrap().is_empty(), "empty catalog");
    db.store(StoreWrite::UserTracks((0..300).map(track).collect())).unwrap();
    let ids = |v: &[(i64, Track)]| v.iter().map(|(_, t)| t.id.clone()).collect::<Vec<_>>();

    let picked = db.radio_candidates("t4", 9, 50).unwrap();
    assert_eq!(picked.len(), 50, "the cap, reached");
    assert!(picked.windows(2).all(|w| w[0].0 < w[1].0), "row order");
    assert!(ids(&picked).contains(&"t4".to_string()), "the seed is a candidate");
    assert!(picked.iter().filter(|(_, t)| t.genre == "Rock").count() >= 50 / 4, "the seed's genre has its pool");
    assert!(picked.iter().filter(|(_, t)| t.artist == "a4").count() >= 50 / 8, "the seed's artist has its pool");
    assert_eq!(ids(&picked), ids(&db.radio_candidates("t4", 9, 50).unwrap()), "deterministic for a seed and salt");
    assert_eq!(db.radio_candidates("nope", 3, 10).unwrap().len(), 10, "an unknown seed still samples the catalog");
    assert!(db.radio_candidates("t4", 9, 0).unwrap().is_empty());

    let every: Vec<String> = (0..300).map(|i| format!("t{i}")).collect();
    assert_eq!(ids(&db.radio_candidates("t4", 9, 2_048).unwrap()), every, "a small catalog is read whole, in row order");
    let orbit = db.orbit_candidates("t4", &["t10", "t11", "nope"], 50).unwrap();
    assert!(orbit.len() <= 50);
    for id in ["t4", "t10", "t11"] {
        assert!(orbit.iter().any(|r| r.0 == id), "{id} is a candidate");
    }
    assert_eq!(db.orbit_candidates("t4", &[], 2_048).unwrap().into_iter().map(|r| r.0).collect::<Vec<_>>(), every);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_pool_seeks_an_index() {
    let dir = std::env::temp_dir().join(format!("orbis-db-radio-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_db, _store, conn) = crate::testing::open(&dir, "orbis.sqlite");
    for cond in ["artist_key = ?1 AND", "genre_resolved = ?1 AND", ""] {
        for range in ["rowid >= ?2", "rowid < ?2"] {
            let sql = format!("EXPLAIN QUERY PLAN {}", pool_sql(cond, range));
            let mut stmt = conn.prepare(&sql).unwrap();
            let plan: Vec<String> = stmt.query_map(params!["x", 5, 10], |r| r.get(3)).unwrap().map(Result::unwrap).collect();
            assert!(plan.iter().all(|d| d.contains("USING") && !d.contains("TEMP B-TREE")), "{sql}: {plan:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_seed_decade_has_its_pool_and_an_unknown_year_none() {
    let dir = std::env::temp_dir().join(format!("orbis-db-radio-decade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "orbis.sqlite");
    db.store(StoreWrite::UserTracks((0..300).map(track).collect())).unwrap();
    // t0..t9 are from the 1970s, everything else from 2001; t4 is a Rock seed of the 1970s, t2 has no year.
    raw.execute_batch(
        "UPDATE tracks SET year = 2001; \
         UPDATE tracks SET year = 1970 + CAST(substr(id, 2) AS INTEGER) WHERE CAST(substr(id, 2) AS INTEGER) < 10; \
         UPDATE tracks SET year = NULL WHERE id = 't2'; UPDATE tracks SET year = 0 WHERE id = 't3';",
    )
    .unwrap();
    let seventies = |v: &[(i64, Track)]| v.iter().filter(|(_, t)| (0..10).any(|i| t.id == format!("t{i}"))).count();
    let picked = db.radio_candidates("t4", 9, 40).unwrap();
    assert!(picked.len() <= 40, "the cap holds with the decade pool");
    let got: Vec<&String> = picked.iter().map(|(_, t)| &t.id).collect();
    assert!(seventies(&picked) >= 8, "the seed and every other 1970s track with a year are candidates: {got:?}");
    for unknown in ["t2", "t3"] {
        assert_eq!(db.radio_candidates(unknown, 9, 40).unwrap().len(), 40, "{unknown}: no decade pool, no panic, the cap still filled");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn decade_candidates_use_the_year_index() {
    let dir = std::env::temp_dir().join(format!("orbis-db-radio-year-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (_db, _store, conn) = crate::testing::open(&dir, "orbis.sqlite");
    // Expected: `SEARCH tracks USING COVERING INDEX idx_tracks_year (…)`, no table read, no sort.
    for sql in DECADE_SQL {
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let plan: Vec<String> = stmt.query_map(params![1970, 5, 10, 1979, 1974], |r| r.get(3)).unwrap().map(Result::unwrap).collect();
        assert!(plan.iter().all(|d| d.contains("COVERING INDEX idx_tracks_year") && !d.contains("TEMP B-TREE")), "{sql}: {plan:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_tracks_are_excluded_from_radio_orbit_and_lens() {
    let dir = std::env::temp_dir().join(format!("orbis-db-radio-missing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "orbis.sqlite");
    db.store(StoreWrite::UserTracks((0..300).map(track).collect())).unwrap();
    raw.execute("UPDATE tracks SET missing = 1 WHERE id = 't5'", []).unwrap();

    assert!(!db.radio_candidates("t4", 9, 2_048).unwrap().iter().any(|(_, t)| t.id == "t5"));
    assert!(!db.orbit_candidates("t4", &[], 2_048).unwrap().iter().any(|r| r.0 == "t5"));
    let lens = db.query_lens(&orbis_types::LensCriteria { online_only: false, ..Default::default() }).unwrap();
    assert!(!lens.track_ids.iter().any(|id| id == "t5"));
    assert_eq!(lens.total_tracks, 299);
    let _ = std::fs::remove_dir_all(&dir);
}
