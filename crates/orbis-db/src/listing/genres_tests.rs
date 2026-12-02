use super::super::genre_facts::statements;
use crate::{OrbisDb, OrbisStore};
use orbis_types::catalog_keys::sort_key;
use orbis_types::library_query::{CANONICAL_GENRES, GenreCards, GroupRow, LibraryQuery, Listing, QuerySort};
use orbis_types::{StoreWrite, Track};
use std::path::PathBuf;

/// `(id, tag, album, has a cover)`: Jazz holds two albums and a placeholder-album track, "Rock" resolves to Pop / Rock.
const TRACKS: [(&str, &str, &str, bool); 7] = [
    ("local-0", "Jazz", "Kind", false),
    ("local-1", "Jazz", "Kind", true),
    ("local-2", "jazz", "Other", true),
    ("local-3", "Jazz", "Local Library", false),
    ("local-4", "Rock", "R", false),
    ("local-5", "Ambient", "Z", false),
    ("local-6", "Zydeco", "Q", false),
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

fn lib(tag: &str) -> Lib {
    let dir = std::env::temp_dir().join(format!("orbis-genres-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
    let tracks: Vec<Track> = TRACKS
        .iter()
        .map(|&(id, genre, album, cover)| Track {
            id: id.into(),
            title: id.into(),
            album: album.into(),
            artist: "A".into(),
            genre: genre.into(),
            duration: 60.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: cover.then(|| PathBuf::from(format!("/covers/{id}.jpg"))),
            audio_path: PathBuf::from(format!("/music/{id}.flac")),
        })
        .collect();
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();
    Lib { _db: db, store, dir }
}

fn cards(s: &OrbisStore, c: GenreCards) -> Vec<GroupRow> {
    let info = s.open_listing(&Listing::Genres(c)).unwrap();
    let mut all = Vec::new();
    for page in 0.. {
        let rows = s.group_page(info.id, page).unwrap();
        if rows.is_empty() {
            break;
        }
        all.extend(rows);
    }
    assert_eq!(all.len() as u64, info.total, "{c:?}");
    all
}

fn names(rows: &[GroupRow]) -> Vec<&str> {
    rows.iter().map(|g| g.name.as_str()).collect()
}

#[test]
fn genre_cards_follow_the_pages_order() {
    let l = lib("cards");
    let by_albums = cards(&l.store, GenreCards { by_albums: true, include_all: false });
    assert_eq!(names(&by_albums), ["Jazz", "Ambient", "Pop / Rock", "Zydeco"]);
    assert_eq!((by_albums[0].track_count, by_albums[0].album_count, by_albums[0].lead_id.as_str()), (4, 2, "local-1"));
    let alpha = cards(&l.store, GenreCards { by_albums: false, include_all: false });
    assert_eq!(names(&alpha), ["Ambient", "Jazz", "Pop / Rock", "Zydeco"]);

    // The canonical genres the library has no tracks of follow, by name, in the by-albums order; by name they interleave.
    let mut missing: Vec<&str> = CANONICAL_GENRES.into_iter().filter(|g| !["Jazz", "Ambient", "Pop / Rock"].contains(g)).collect();
    missing.sort_by_key(|g| sort_key(g));
    let all = cards(&l.store, GenreCards { by_albums: true, include_all: true });
    assert_eq!(names(&all)[..4], ["Jazz", "Ambient", "Pop / Rock", "Zydeco"]);
    assert_eq!(names(&all)[4..], missing[..]);
    assert!(all[4..].iter().all(|g| (g.track_count, g.album_count, g.lead_id.as_str()) == (0, 0, "")));
    let mut want: Vec<&str> = missing.clone();
    want.extend(["Ambient", "Jazz", "Pop / Rock", "Zydeco"]);
    want.sort_by_key(|g| sort_key(g));
    assert_eq!(names(&cards(&l.store, GenreCards { by_albums: false, include_all: true })), want);
}

#[test]
fn genre_facts_count_the_genres_own_rows() {
    let l = lib("facts");
    let f = l.store.genre_facts("JAZZ", 5).unwrap();
    assert_eq!((f.tracks, f.albums, f.first_id.as_deref()), (4, 2, Some("local-0")));
    assert_eq!(f.cover, Some(PathBuf::from("/covers/local-1.jpg")));
    let cards: Vec<_> = f.cards.iter().map(|c| (c.lead.id.as_str(), c.track_ids.to_vec())).collect();
    assert_eq!(cards, [("local-1", vec!["local-0".to_string(), "local-1".into()]), ("local-2", vec!["local-2".to_string()])]);
    assert_eq!(l.store.genre_facts("jazz", 1).unwrap().cards.len(), 1);
    assert_eq!(l.store.genre_facts("Blues", 5).unwrap(), orbis_types::GenreFacts::default());
    // The table filters the same genre the facts count.
    let q = LibraryQuery { focus_genre: Some("JAZZ".into()), local_only: true, sort: QuerySort::Index, ..Default::default() };
    assert_eq!(l.store.open_listing(&Listing::Tracks(q)).unwrap().total, 4);
}

#[test]
fn genre_statements_seek_the_genre_index() {
    let l = lib("plan");
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    let q = LibraryQuery { focus_genre: Some("Jazz".into()), local_only: true, sort: QuerySort::Index, ..Default::default() };
    let (fw, _) = crate::library_query::from_where(&q);
    // Ordering and grouping one genre's rows may use a temp b-tree (the rows are the genre's only); none may scan `tracks`
    // (the local-library rule's one-off subquery over `t2` is not per row).
    for sql in statements(&fw) {
        let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let mut rows = stmt.raw_query();
        while let Some(row) = rows.next().unwrap() {
            let detail: String = row.get(3).unwrap();
            assert!(!(detail.starts_with("SCAN tracks") && !detail.contains("INDEX")), "{detail}\n{sql}");
        }
    }
}
