use super::{entries, ids};
use crate::OrbisStore;
use crate::queue_store::{QueueModel, QueueStore};
use crate::testing::RawWriter;
use orbis_types::Track;
use orbis_types::library_query::{LibraryQuery, QuerySort};

fn track(id: &str, title: &str, duration: f64) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "A".into(),
        artist: "X".into(),
        genre: "Jazz".into(),
        duration,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/x/{id}.flac").into(),
    }
}

fn store(tag: &str, tracks: &[Track]) -> (RawWriter, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("orbis-qs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = RawWriter::open(&dir.join("db.sqlite"));
    if !tracks.is_empty() {
        s.store(orbis_types::StoreWrite::UserTracks(tracks.to_vec())).unwrap();
        s.sync_display(tracks).unwrap();
    }
    (s, dir)
}

fn sample_model() -> QueueModel {
    let mut qm = QueueModel::default();
    let start: Vec<String> = (0..11).map(|i| format!("t{}", i % 7)).collect();
    qm.replace(entries(&start), Some((3, 17)));
    qm.remove_rows(&[4]);
    qm
}

fn assert_loaded(s: &RawWriter, want: &QueueModel, slot: u64) {
    let (got, got_slot) = QueueStore::load(&s.conn).unwrap().expect("saved");
    assert_eq!(got_slot, slot);
    assert_eq!(got.shuffled(), want.shuffled());
    let rows = |m: &QueueModel| m.queue.iter().map(|e| (e.row, e.dur)).collect::<Vec<_>>();
    assert_eq!(rows(&got), rows(want));
    assert_eq!(got.base, want.base);
}

#[test]
fn save_then_load_roundtrips() {
    let (s, dir) = store("roundtrip", &[]);
    assert!(QueueStore::load(&s.conn).unwrap().is_none(), "nothing saved yet");
    let mut qm = sample_model();
    QueueStore::save(&s.conn, &qm, 4).unwrap();
    assert_loaded(&s, &qm, 4);
    qm.unshuffle();
    qm.truncate_after(2);
    QueueStore::save(&s.conn, &qm, 1).unwrap();
    assert_loaded(&s, &qm, 1);
    qm.clear();
    QueueStore::save(&s.conn, &qm, 0).unwrap();
    assert_loaded(&s, &qm, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_in_batches_matches_one_pass() {
    let (s, dir) = store("batched", &[]);
    let qm = sample_model();
    QueueStore::save_batched(&s.conn, &qm, 2, 2).unwrap();
    assert_loaded(&s, &qm, 2);
    let tables: i64 =
        s.conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name LIKE 'queue_%_next' OR name LIKE 'queue_%_old'", [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 0, "no shadow tables left behind");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fill_from_query_freezes_order() {
    let tracks: Vec<Track> =
        ["Delta", "Alpha", "Echo", "Charlie", "Bravo"].iter().enumerate().map(|(i, t)| track(&format!("t{i}"), t, 10.0 + i as f64)).collect();
    let (mut s, dir) = store("from-query", &tracks);
    let q = LibraryQuery { sort: QuerySort::Title, ..Default::default() };
    let filled = QueueStore::fill_from_query(&s.conn, &q, |_| true).unwrap();
    let order = ids(&["t1", "t4", "t3", "t0", "t2"]);
    let rows: Vec<i64> = filled.iter().map(|e| e.row).collect();
    assert_eq!(QueueStore::ids_for_rows(&s.conn, &rows).unwrap(), order);
    assert_eq!(filled.iter().map(|e| e.dur).collect::<Vec<_>>(), [11.0, 14.0, 13.0, 10.0, 12.0]);
    assert_eq!(QueueStore::fill_from_query(&s.conn, &q, |id| id != "t4").unwrap().len(), 4, "`keep` filters by id");
    let mut qm = QueueModel::default();
    qm.replace(filled, None);
    QueueStore::save(&s.conn, &qm, 2).unwrap();

    let mut changed = tracks.clone();
    changed[2].title = "Aardvark".into();
    changed.push(track("t5", "Zulu", 1.0));
    s.store(orbis_types::StoreWrite::UserTracks(changed.clone())).unwrap();
    s.sync_display(&changed).unwrap();
    let r = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
    let listing = r.open_listing(&orbis_types::library_query::Listing::Tracks(q.clone())).unwrap().id;
    assert_ne!(r.track_page(listing, 0).unwrap(), order, "the library order moved");
    assert_loaded(&s, &qm, 2);
    let queued: Vec<i64> = qm.queue.iter().map(|e| e.row).collect();
    assert_eq!(QueueStore::ids_for_rows(&s.conn, &queued).unwrap(), order, "the queue did not");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rows_and_ids_map_both_ways() {
    let (s, dir) = store("rows-ids", &[track("t0", "A", 10.0), track("t1", "B", 11.0)]);
    let found = QueueStore::rows_for_ids(&s.conn, &ids(&["t1", "nope", "t0", "t1"])).unwrap();
    let got: Vec<(&str, f32)> = found.iter().map(|(id, _, dur)| (id.as_str(), *dur)).collect();
    assert_eq!(got, [("t1", 11.0), ("t0", 10.0), ("t1", 11.0)], "unknown ids left out; order and duplicates kept");
    let rows: Vec<i64> = found.iter().map(|(_, row, _)| *row).collect();
    s.conn.execute("DELETE FROM tracks WHERE id = 't0'", []).unwrap();
    assert_eq!(QueueStore::ids_for_rows(&s.conn, &rows).unwrap(), ["t1", "", "t1"], "a row that left the catalog reads as empty");
    let _ = std::fs::remove_dir_all(&dir);
}
