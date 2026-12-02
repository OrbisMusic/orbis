#![allow(clippy::unwrap_used)]

use super::super::Order;
use super::statements;
use crate::{OrbisDb, OrbisStore};
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use orbis_types::{StoreWrite, Track};
use std::path::PathBuf;

/// `(id, title, artist, album, genre)`.
const TRACKS: [(&str, &str, &str, &str, &str); 6] = [
    ("t0", "Blue Train", "John Coltrane", "Blue Train", "Jazz"),
    ("t1", "So What", "Miles Davis", "Kind of Blue", "Jazz"),
    ("t2", "Freddie", "miles davis", "Kind of Blue", "Jazz"),
    ("t3", "Rock On", "X", "", "Bluesy"),
    ("t4", "Other", "Blue Man", "Z", "Pop"),
    ("t5", "Fuzzy", "Y", "Q", "Pop"),
];

struct Lib {
    _db: OrbisDb,
    store: OrbisStore,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn track((id, title, artist, album, genre): (&str, &str, &str, &str, &str)) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 60.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from(format!("/music/{id}.flac")),
    }
}

fn lib(tag: &str, tracks: Vec<Track>) -> Lib {
    let dir = std::env::temp_dir().join(format!("orbis-search-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();
    Lib { _db: db, store, dir }
}

fn listing(s: &OrbisStore, q: &str) -> Vec<String> {
    let q = LibraryQuery { any_q: q.into(), sort: QuerySort::Index, ..Default::default() };
    let id = s.open_listing(&Listing::Tracks(q)).unwrap().id;
    s.track_page(id, 0).unwrap()
}

#[test]
fn search_section_puts_hits_first_then_text_matches() {
    let l = lib("section", TRACKS.map(track).to_vec());
    assert_eq!(listing(&l.store, "blue"), ["t0", "t1", "t2", "t3", "t4"], "title, album, genre or artist");
    let hits = ["t5", "t2", "t5", "gone"].map(String::from);
    let s = l.store.search_section("blue", &hits).unwrap();
    let ids = |v: &[Track]| v.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&s.hits), ["t5", "t2"], "hit order, each once, only rows the library shows");
    assert_eq!(s.hits_in_listing, 1, "t2 is in the listing too");
    let albums: Vec<(String, Vec<String>)> = s.albums.iter().map(|a| (a.lead.id.clone(), a.track_ids.to_vec())).collect();
    let want = [("t5", vec!["t5"]), ("t2", vec!["t2", "t1"]), ("t0", vec!["t0"]), ("t4", vec!["t4"])];
    assert_eq!(albums, want.map(|(lead, ids)| (lead.to_string(), ids.into_iter().map(String::from).collect())));
    assert_eq!(s.artists, ["Blue Man"]);
    assert_eq!(l.store.search_section("miles", &[]).unwrap().artists, ["Miles Davis"], "one per lowercase, first seen");
    assert_eq!(l.store.search_section("miles", &["t2".to_owned()]).unwrap().artists, ["miles davis"], "a hit comes first");
}

#[test]
fn search_statements_use_an_index() {
    let tracks: Vec<Track> = (0..2_000)
        .map(|i| {
            let (id, title, artist, album) = (format!("t{i}"), format!("Song {i}"), format!("Artist {}", i % 50), format!("Album {}", i % 200));
            track((id.as_str(), title.as_str(), artist.as_str(), album.as_str(), "Jazz"))
        })
        .collect();
    let l = lib("plan", tracks);
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    let q = LibraryQuery { any_q: "song 1".into(), sort: QuerySort::Index, ..Default::default() };
    let order = Order::of(&Listing::Tracks(q));
    for sql in statements().into_iter().chain(order.statements("tracks.id")).chain(order.statements(&order.key_columns())) {
        let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let mut rows = stmt.raw_query();
        while let Some(row) = rows.next().unwrap() {
            let detail: String = row.get(3).unwrap();
            let full_scan = detail.starts_with("SCAN") && !detail.contains("INDEX");
            assert!(!full_scan && !detail.contains("TEMP B-TREE"), "{detail}\n{sql}");
        }
    }
}
