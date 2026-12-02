use super::super::Order;
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use orbis_types::{PersistedSession, Playlist, StoreWrite, Track};

fn track(i: usize) -> Track {
    Track {
        id: format!("t{i}"),
        title: format!("Title {}", i % 7),
        album: format!("Album {}", i % 11),
        artist: format!("Artist {}", i % 5),
        genre: "Jazz".into(),
        duration: 60.0,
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
fn playlist_and_liked_album_listings_read_by_index() {
    let dir = std::env::temp_dir().join(format!("orbis-user-listing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
    let tracks: Vec<Track> = (0..600).map(track).collect();
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks.clone())).unwrap();
    // Every third track twice over: a track can sit in a playlist more than once.
    let mut songs: Vec<String> = tracks.iter().step_by(3).map(|t| t.id.clone()).collect();
    songs.push("t0".into());
    let playlists = vec![Playlist { key: "p".into(), name: "P".into(), songs, smart: None }];
    let session = PersistedSession { liked: tracks.iter().step_by(5).map(|t| t.id.clone()).collect(), playlists, ..Default::default() };
    db.store(StoreWrite::Session(Box::new(session))).unwrap();

    // The read-only store cannot ANALYZE; plans are checked on a connection that sees the fresh statistics.
    let raw = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    let plans = |order: &Order, select: &str| -> Vec<String> {
        let mut out = Vec::new();
        for sql in order.statements(select) {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                out.push(row.get::<_, String>(3).unwrap());
            }
        }
        out
    };
    // The playlist's own order seeks its primary key, both ways, with no sort.
    for asc in [true, false] {
        let q = LibraryQuery { playlist: Some("p".into()), sort: QuerySort::Index, asc, ..Default::default() };
        for detail in plans(&Order::of(&Listing::Tracks(q.clone())), "p.slot, tracks.id") {
            assert!(!detail.starts_with("SCAN tracks") && !detail.contains("TEMP B-TREE"), "{q:?}: {detail}");
        }
    }
    // The liked albums walk the likes and look tracks up by id: the library is never scanned.
    for filter in ["", "title 1"] {
        for detail in plans(&Order::of(&Listing::LikedAlbums(filter.into())), "g.key") {
            assert!(!detail.starts_with("SCAN tracks"), "{filter:?}: {detail}");
        }
    }

    let q = LibraryQuery { playlist: Some("p".into()), sort: QuerySort::Index, ..Default::default() };
    let info = store.open_listing(&Listing::Tracks(q)).unwrap();
    assert_eq!(info.total, 201, "the duplicate is its own row");
    let page = store.slot_page(info.id, 0).unwrap();
    assert_eq!((page[0].clone(), page[1].clone()), ((0, "t0".to_string()), (1, "t3".to_string())));
    assert_eq!(store.slot_page(info.id, 0).unwrap().last().unwrap(), &(200, "t0".to_string()));
    let albums = store.open_listing(&Listing::LikedAlbums(String::new())).unwrap();
    let first = store.group_page(albums.id, 0).unwrap();
    assert_eq!(first.len() as u64, albums.total);
    assert_eq!(first[0].lead_id, "t595", "the newest liked track leads the first album");
    let _ = std::fs::remove_dir_all(&dir);
}
