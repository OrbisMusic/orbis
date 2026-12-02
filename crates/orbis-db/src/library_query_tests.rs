use crate::OrbisStore;
use orbis_types::Track;
use orbis_types::catalog_keys::contains_ci;
use orbis_types::library_query::{LibraryQuery, QuerySort};

fn track(id: &str, title: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "A".into(),
        artist: "X".into(),
        genre: "Jazz".into(),
        duration: 1.0,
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

fn store(tag: &str, tracks: &[Track]) -> (OrbisStore, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("orbis-lq-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (_db, s, _) = crate::testing::open(&dir, "db.sqlite");
    let mut w = crate::testing::RawWriter::open(&dir.join("db.sqlite"));
    w.store(orbis_types::StoreWrite::UserTracks(tracks.to_vec())).unwrap();
    w.sync_display(tracks).unwrap();
    (s, dir)
}

fn titled(s: &OrbisStore, needle: &str) -> Vec<String> {
    let q = LibraryQuery { title_q: needle.into(), sort: QuerySort::Index, ..Default::default() };
    let id = s.open_listing(&orbis_types::library_query::Listing::Tracks(q)).unwrap().id;
    s.track_page(id, 0).unwrap()
}

#[test]
fn search_matches_contains_ci_for_short_and_unicode_queries() {
    let titles = ["Đồi Cỏ Non", "Hương Sen", "Ngủ ngon", "ab", "NG"];
    let tracks: Vec<Track> = titles.iter().enumerate().map(|(i, t)| track(&format!("t{i}"), t)).collect();
    let (s, dir) = store("fts-search", &tracks);
    for needle in ["ng", "đồi", "cỏ n", "sen", "a", "ngủ ng", "ồi c"] {
        let want: Vec<String> = tracks.iter().filter(|t| contains_ci(&t.title, needle)).map(|t| t.id.clone()).collect();
        assert_eq!(titled(&s, needle), want, "{needle}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fts_follows_display_changes() {
    let tracks = vec![track("a", "Blue in Green"), track("b", "So What")];
    let (s, dir) = store("fts-follow", &tracks);
    assert_eq!(titled(&s, "green"), ["a"]);
    crate::testing::RawWriter::open(&dir.join("db.sqlite")).sync_display(&[track("a", "Flamenco Sketches"), tracks[1].clone()]).unwrap();
    assert!(titled(&s, "green").is_empty());
    assert_eq!(titled(&s, "sketch"), ["a"]);
    let fts_rows: i64 = s.conn.query_row("SELECT COUNT(*) FROM tracks_fts", [], |r| r.get(0)).unwrap();
    assert_eq!(fts_rows, 2, "one index row per track, the old title deleted");
    let _ = std::fs::remove_dir_all(&dir);
}
