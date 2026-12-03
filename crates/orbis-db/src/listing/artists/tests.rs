#![allow(clippy::unwrap_used)]

use super::Order;
use crate::{OrbisDb, OrbisStore};
use orbis_types::artist_view::{ArtistQuery, ArtistSort};
use orbis_types::library_query::{GroupRow, Listing};
use orbis_types::{PersistedSession, StoreWrite, Track};
use std::path::PathBuf;

fn track(id: &str, artist: &str, album: &str, genre: &str, rate: u32, lossy: bool) -> Track {
    Track {
        id: id.into(),
        title: format!("T-{id}"),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 180.0,
        sample_rate: rate,
        bit_depth: 24,
        format: if lossy { "MP3".into() } else { "FLAC".into() },
        is_lossy: lossy,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/x/{id}.flac").into(),
    }
}

/// The library of the Artists page's old unit tests: Zeta (lossy, liked), Alpha (3 tracks, 2 albums, spelled two ways), Beta (3 albums).
fn tracks() -> Vec<Track> {
    vec![
        track("1", "Zeta Trio", "Dawn", "Jazz", 44_100, true),
        track("2", "Alpha Ensemble", "Pulse", "Jazz", 96_000, false),
        track("3", "alpha ensemble", "Echo", "Jazz", 96_000, false),
        track("4", "Alpha Ensemble", "Echo", "Jazz", 96_000, false),
        track("5", "Beta Band", "A1", "Rock", 48_000, false),
        track("6", "Beta Band", "A2", "Rock", 48_000, false),
        track("7", "Beta Band", "A3", "Rock", 48_000, false),
    ]
}

struct Lib {
    db: OrbisDb,
    store: OrbisStore,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn lib(tag: &str) -> Lib {
    let dir = std::env::temp_dir().join(format!("orbis-artists-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
    let tracks = tracks();
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();
    let mut session = PersistedSession { liked: vec!["1".into()], ..Default::default() };
    session.ratings.insert("ar:beta band".into(), 3);
    session.ratings.insert("ar:zeta trio".into(), 1);
    db.store(StoreWrite::Session(Box::new(session))).unwrap();
    Lib { db, store, dir }
}

fn cards(l: &Lib, q: &ArtistQuery) -> Vec<GroupRow> {
    let info = l.store.open_listing(&Listing::Artists(q.clone())).unwrap();
    let rows: Vec<GroupRow> = (0..).map(|p| l.store.group_page(info.id, p).unwrap()).take_while(|p| !p.is_empty()).flatten().collect();
    assert_eq!(rows.len() as u64, info.total, "{q:?}");
    rows
}

fn names(l: &Lib, q: &ArtistQuery) -> Vec<String> {
    cards(l, q).into_iter().map(|g| g.name).collect()
}

fn query(sort: ArtistSort, fav_only: bool, filter: &str) -> ArtistQuery {
    ArtistQuery { sort, fav_only, filter: filter.into(), ..Default::default() }
}

#[test]
fn artist_cards_sort_filter_and_count_like_the_old_grid() {
    let l = lib("grid");
    let all = |sort| names(&l, &query(sort, false, ""));
    assert_eq!(all(ArtistSort::ByName), ["Alpha Ensemble", "Beta Band", "Zeta Trio"]);
    assert_eq!(all(ArtistSort::ByAlbums), ["Beta Band", "Alpha Ensemble", "Zeta Trio"]);
    assert_eq!(all(ArtistSort::ByTracks), ["Beta Band", "Alpha Ensemble", "Zeta Trio"], "tied tracks: more albums first");
    assert_eq!(all(ArtistSort::ByFormat), ["Alpha Ensemble", "Beta Band", "Zeta Trio"]);
    assert_eq!(all(ArtistSort::ByRating), ["Beta Band", "Zeta Trio", "Alpha Ensemble"], "unrated last");
    let alpha = &cards(&l, &ArtistQuery::default())[0];
    assert_eq!((alpha.key.as_str(), alpha.track_count, alpha.album_count, alpha.lead_id.as_str()), ("alpha ensemble", 3, 2, "2"));

    assert_eq!(names(&l, &query(ArtistSort::ByName, true, "")), ["Zeta Trio"], "has a liked track");
    assert_eq!(names(&l, &query(ArtistSort::ByTracks, false, "dawn")), ["Zeta Trio"], "album name");
    assert_eq!(names(&l, &query(ArtistSort::ByName, false, "  ROCK ")), ["Beta Band"], "genre, trimmed, any case");
    assert_eq!(names(&l, &query(ArtistSort::ByName, false, "ensemble")), ["Alpha Ensemble"], "key");
    assert!(names(&l, &query(ArtistSort::ByName, true, "rock")).is_empty());
    assert_eq!(l.store.artist_total().unwrap(), 3);
}

#[test]
fn play_fill_lists_each_artists_tracks_in_grid_order() {
    let l = lib("fill");
    let ids = |q: &ArtistQuery| {
        let rows: Vec<i64> = l.db.fill_queue_artists(q, |_| true).unwrap().iter().map(|e| e.row).collect();
        l.db.ids_for_rows(&rows).unwrap()
    };
    assert_eq!(ids(&query(ArtistSort::ByTracks, false, "")), ["5", "6", "7", "2", "3", "4", "1"]);
    assert_eq!(ids(&query(ArtistSort::ByName, false, "ambient")), Vec::<String>::new());
    assert_eq!(ids(&query(ArtistSort::ByName, false, "jazz")), ["2", "3", "4", "1"]);
    assert_eq!(l.db.fill_queue_artists(&ArtistQuery::default(), |id| id != "2").unwrap().len(), 6, "`keep` filters by id");
}

fn plan(conn: &rusqlite::Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let mut rows = stmt.raw_query();
    let mut out = Vec::new();
    while let Some(row) = rows.next().unwrap() {
        out.push(row.get(3).unwrap());
    }
    out
}

/// Every statement of every sort, filtered or not: the lead track is found by an index seek, never a scan per card
/// (the `CROSS JOIN` order `groups_from` documents). Unfiltered, the cards group off `idx_cards_artist` alone; the
/// format sort and the text filter read track rows (see the shortcut in `artists.rs`).
#[test]
fn artist_pages_group_off_the_covering_index() {
    let l = lib("plan");
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    let select = crate::library_query::group_select(orbis_types::library_query::GroupKind::Artist);
    let sorts = [ArtistSort::ByName, ArtistSort::ByAlbums, ArtistSort::ByTracks, ArtistSort::ByFormat, ArtistSort::ByRating];
    let mut cases: Vec<(ArtistQuery, bool)> = sorts.map(|sort| (query(sort, false, ""), sort != ArtistSort::ByFormat)).to_vec();
    cases.push((query(ArtistSort::ByName, true, "a"), false));
    for (q, covered) in cases {
        let order = Order::of(&Listing::Artists(q.clone()));
        for sql in order.statements(&select).into_iter().chain(order.statements(&order.key_columns())) {
            let lines = plan(&raw, &sql);
            assert!(!lines.iter().any(|d| d.starts_with("SCAN f")), "{q:?}: {lines:?}\n{sql}");
            if covered {
                let row_scan =
                    |d: &String| d.starts_with("SCAN") && matches!(d.split_whitespace().nth(1), Some("t" | "tracks")) && !d.contains("COVERING INDEX");
                assert!(!lines.iter().any(row_scan) && !lines.iter().any(|d| d.contains("FOR GROUP BY")), "{q:?}: {lines:?}\n{sql}");
                assert!(lines.iter().any(|d| d.starts_with("SEARCH t USING COVERING INDEX idx_cards_artist (visible=?)")), "{q:?}: {lines:?}\n{sql}");
            }
        }
    }
}

#[test]
fn artist_focus_filters_format_genre_and_rating() {
    let l = lib("focus");
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    let q_lossless = ArtistQuery { focus_format: Some("lossless".into()), ..Default::default() };
    let q_rating = ArtistQuery { min_rating: 4, ..Default::default() };
    let all_n = super::count(&raw, &ArtistQuery::default()).unwrap();
    assert!(all_n >= 1);
    assert!(super::count(&raw, &q_lossless).unwrap() <= all_n);
    assert_eq!(super::count(&raw, &q_rating).unwrap(), cards(&l, &q_rating).len() as u64);
    assert_eq!(super::count(&raw, &ArtistQuery { focus_genre: Some("no-such-genre".into()), ..Default::default() }).unwrap(), 0);
}
