#![allow(clippy::unwrap_used)]

use super::Order;
use crate::{Error, OrbisDb, OrbisStore};
use orbis_types::Track;
use orbis_types::library_query::{GroupKind, GroupRow, LibraryQuery, Listing, ListingId, PAGE_ROWS, QuerySort};
use orbis_types::{PersistedSession, StoreWrite};
use std::path::PathBuf;

const TITLES: [&str; 9] = ["Ngủ ngon", "Hương Sen", "So What", "so what", "Đồi Cỏ Non", "Anh ơi", "", "Thanh xuân", "Ångström"];
const ARTISTS: [&str; 7] = ["Miles Davis", "miles davis", "Đạt", "", "Unknown Artist", "Zeta", "Bond"];
const ALBUMS: [&str; 6] = ["Kind of Blue", "Local Library", "Nhạc Trẻ 2", "", "Zed", "A"];
const GENRES: [&str; 6] = ["Jazz", "Lossless", "rock", "Nhạc Trẻ", "", "Classical"];
const FORMATS: [(&str, u32, u8, bool, bool); 5] = [
    ("FLAC", 44_100, 16, false, false),
    ("flac", 96_000, 24, false, false),
    ("MP3", 44_100, 16, true, false),
    ("DSF", 2_822_400, 1, false, true),
    ("WAV", 48_000, 24, false, false),
];
const SORTS: [QuerySort; 9] = [
    QuerySort::Index,
    QuerySort::Title,
    QuerySort::Duration,
    QuerySort::Artist,
    QuerySort::Album,
    QuerySort::Format,
    QuerySort::Genre,
    QuerySort::Rating,
    QuerySort::Plays,
];
pub(super) const KINDS: [GroupKind; 3] = [GroupKind::Album, GroupKind::Artist, GroupKind::Genre];

fn fixture(n: usize) -> Vec<Track> {
    (0..n)
        .map(|i| {
            let (format, sample_rate, bit_depth, is_lossy, is_dsd) = FORMATS[i * 7 % 5];
            Track {
                id: if i % 3 == 0 { format!("seed-{i}") } else { format!("local-{i}") },
                title: TITLES[i * 5 % 9].into(),
                album: ALBUMS[i * 5 % 6].into(),
                artist: ARTISTS[i % 7].into(),
                genre: GENRES[i * 11 % 6].into(),
                duration: (i % 13) as f64 * 10.0,
                sample_rate,
                bit_depth,
                format: format.into(),
                is_lossy,
                is_dsd,
                wave: Vec::new(),
                cover_path: (i % 4 == 0).then(|| PathBuf::from(format!("/covers/{i}.jpg"))),
                audio_path: PathBuf::from(format!("/music/{i}.flac")),
            }
        })
        .collect()
}

pub(super) struct Lib {
    db: OrbisDb,
    store: OrbisStore,
    tracks: Vec<Track>,
    pub(super) dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Saved, mirrored in display order, with likes, ratings and play counts: the state the UI keeps.
pub(super) fn lib(tag: &str, n: usize) -> Lib {
    let dir = std::env::temp_dir().join(format!("orbis-listing-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
    let tracks = fixture(n);
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks.clone())).unwrap();
    let mut session = PersistedSession { liked: tracks.iter().step_by(7).map(|t| t.id.clone()).collect(), ..Default::default() };
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            session.ratings.insert(format!("t:{}", t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            session.play_counts.insert(t.id.clone(), (i % 4) as u32);
        }
    }
    db.store(StoreWrite::Session(Box::new(session))).unwrap();
    Lib { db, store, tracks, dir }
}

/// Every page of a fresh listing joined, checking each full page but the last.
fn all_tracks(s: &OrbisStore, q: &LibraryQuery) -> Vec<String> {
    let info = s.open_listing(&Listing::Tracks(q.clone())).unwrap();
    let mut all = Vec::new();
    for page in 0.. {
        let rows = s.track_page(info.id, page).unwrap();
        assert!(rows.len() as u64 == PAGE_ROWS || all.len() as u64 + rows.len() as u64 == info.total, "short page {page}");
        if rows.is_empty() {
            break;
        }
        all.extend(rows);
    }
    assert_eq!(all.len() as u64, info.total, "{q:?}");
    all
}

fn all_groups(s: &OrbisStore, kind: GroupKind) -> Vec<GroupRow> {
    let info = s.open_listing(&Listing::Groups(kind)).unwrap();
    let mut all = Vec::new();
    for page in 0.. {
        let rows = s.group_page(info.id, page).unwrap();
        if rows.is_empty() {
            break;
        }
        all.extend(rows);
    }
    assert_eq!(all.len() as u64, info.total, "{kind:?}");
    all
}

fn queries() -> Vec<LibraryQuery> {
    let filters = [
        LibraryQuery::default(),
        LibraryQuery { liked_only: true, ..Default::default() },
        LibraryQuery { liked_only: true, liked_order: true, ..Default::default() },
        LibraryQuery { title_q: "anh".into(), ..Default::default() },
        LibraryQuery { focus_format: Some("FLAC".into()), ..Default::default() },
    ];
    let mut all = Vec::new();
    for f in &filters {
        for sort in SORTS {
            for asc in [true, false] {
                all.push(LibraryQuery { sort, asc, ..f.clone() });
            }
        }
    }
    all
}

/// The same listing in one statement, no pages: what the joined pages must equal.
fn one_read<T>(s: &OrbisStore, listing: &Listing, select: &str, f: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>) -> Vec<T> {
    let order = Order::of(listing);
    let sql = format!("SELECT {select}{}{}", order.from_where, crate::library_query::order_clause(&order.keys));
    let mut stmt = s.conn.prepare(&sql).unwrap();
    stmt.query_map(rusqlite::params_from_iter(&order.args), f).unwrap().map(Result::unwrap).collect()
}

/// Ties on equal keys, empty tags, both directions and anchors past several `extend`s (20 pages).
#[test]
fn listing_pages_match_one_ordered_read() {
    let l = lib("pages", 5_000);
    for q in queries() {
        let want: Vec<String> = one_read(&l.store, &Listing::Tracks(q.clone()), "tracks.id", |r| r.get(0));
        assert!(!want.is_empty(), "{q:?} selects nothing");
        assert_eq!(all_tracks(&l.store, &q), want, "{q:?}");
    }
    for kind in KINDS {
        let want = one_read(&l.store, &Listing::Groups(kind), &crate::library_query::group_select(kind), crate::library_query::group_row);
        assert_eq!(all_groups(&l.store, kind), want, "{kind:?}");
    }
}

/// The order the `OFFSET` reads gave before keyset pages replaced them (checked against them, then written down).
#[test]
fn listing_order_is_unchanged() {
    let l = lib("snapshot", 14);
    let short = |ids: Vec<String>| ids.into_iter().map(|s| s.replace("local-", "l").replace("seed-", "s")).collect::<Vec<_>>();
    let format_desc = LibraryQuery { sort: QuerySort::Format, asc: false, ..Default::default() };
    let s = ["l2", "l7", "s12", "l1", "s6", "l11", "s0", "l5", "l10", "s3", "l8", "l13", "l4", "s9"];
    assert_eq!(short(all_tracks(&l.store, &format_desc)), s);
    let rating = LibraryQuery { sort: QuerySort::Rating, asc: true, ..Default::default() };
    let s = ["l5", "l11", "l4", "l10", "s3", "s9", "l2", "l8", "l1", "l7", "l13", "s0", "s6", "s12"];
    assert_eq!(short(all_tracks(&l.store, &rating)), s);
    let titled = LibraryQuery { title_q: "anh".into(), sort: QuerySort::Artist, asc: false, ..Default::default() };
    assert_eq!(short(all_tracks(&l.store, &titled)), ["l5", "l1", "l10"]);
    let artists: Vec<(String, u64)> = all_groups(&l.store, GroupKind::Artist).into_iter().map(|g| (g.name, g.track_count)).collect();
    let s = [("Bond", 2), ("Miles Davis", 4), ("Unknown Artist", 4), ("Zeta", 2), ("Đạt", 2)];
    assert_eq!(artists, s.map(|(n, c)| (n.to_string(), c)));
}

#[test]
fn every_listing_query_uses_an_index() {
    let l = lib("plan", 2_000);
    // The read-only store cannot ANALYZE; plans are checked on a connection that sees the fresh statistics.
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    let liked = LibraryQuery { liked_only: true, liked_order: true, sort: QuerySort::Index, ..Default::default() };
    let unfiltered = SORTS.into_iter().flat_map(|sort| [true, false].map(|asc| LibraryQuery { sort, asc, ..Default::default() }));
    for q in unfiltered.chain([liked.clone(), LibraryQuery { asc: false, ..liked }]) {
        let order = Order::of(&Listing::Tracks(q.clone()));
        for sql in order.statements("tracks.id").into_iter().chain(order.statements(&order.key_columns())) {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                let full_scan = detail.starts_with("SCAN") && !detail.contains("INDEX");
                assert!(!full_scan && !detail.contains("TEMP B-TREE"), "{q:?}: {detail}\n{sql}");
            }
        }
    }
}

#[test]
fn a_catalog_change_closes_older_listings() {
    let l = lib("generation", 600);
    let q = LibraryQuery { sort: QuerySort::Index, ..Default::default() };
    let before = l.store.open_listing(&Listing::Tracks(q.clone())).unwrap();
    assert_eq!(l.store.track_page(before.id, 2).unwrap().len(), 600 - 2 * PAGE_ROWS as usize);
    // The display order flips: pages of the old listing would mix rows of both orders at their seams.
    let reversed: Vec<Track> = l.tracks.iter().rev().cloned().collect();
    l.db.sync_display(std::sync::Arc::new(reversed.clone())).unwrap();
    assert!(matches!(l.store.track_page(before.id, 1), Err(Error::ListingClosed(_))), "the UI reopens");
    let after = l.store.open_listing(&Listing::Tracks(q.clone())).unwrap();
    assert!(after.generation > before.generation);
    assert_eq!(l.store.track_page(after.id, 0).unwrap()[0], reversed[0].id);
    // Writes that change no listing (the queue, a re-save of the same session) keep it open.
    l.db.save_queue_slot(3, l.db.restore_epoch()).unwrap();
    l.db.sync_display(std::sync::Arc::new(reversed)).unwrap();
    let session = l.store.load_session(&[]).expect("load session");
    l.db.store(StoreWrite::Session(Box::new(session))).unwrap();
    assert_eq!(l.store.open_listing(&Listing::Tracks(q)).unwrap().generation, after.generation);
    assert!(l.store.track_page(after.id, 1).is_ok());
}

#[test]
fn listings_are_bounded_and_ids_never_reused() {
    let l = lib("lru", 40);
    let open = |sort| l.store.open_listing(&Listing::Tracks(LibraryQuery { sort, ..Default::default() })).unwrap().id;
    let first = open(QuerySort::Title);
    let ids: Vec<ListingId> = [QuerySort::Album, QuerySort::Genre, QuerySort::Plays].map(open).to_vec();
    assert_eq!(l.store.track_page(first, 0).unwrap().len(), 40, "touched: now the newest");
    let fifth = open(QuerySort::Title);
    assert!(matches!(l.store.track_page(ids[0], 0), Err(Error::ListingClosed(_))), "the coldest is evicted");
    assert!(l.store.track_page(first, 0).is_ok());
    assert!(fifth.0 > ids[2].0 && ids[2].0 > first.0);
    assert!(l.store.track_page(fifth, 1).unwrap().is_empty(), "past the end");
    assert!(matches!(l.store.group_page(fifth, 0), Err(Error::ListingClosed(_))), "a track listing has no cards");
}

#[test]
fn rows_keep_the_order_of_ids() {
    let l = lib("rows", 10);
    let ids = vec![l.tracks[4].id.clone(), "missing".into(), l.tracks[1].id.clone()];
    let rows = l.store.rows(&ids).unwrap();
    assert_eq!(rows.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), [ids[0].as_str(), ids[2].as_str()]);
    assert_eq!((rows[0].title.as_str(), rows[0].cover_path.as_ref()), (l.tracks[4].title.as_str(), l.tracks[4].cover_path.as_ref()));
}
