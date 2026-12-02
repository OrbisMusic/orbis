//! The Composers and Compositions listings: their groups, queue fills, and the plans of every statement they run.

use super::{composers, compositions};
use crate::{OrbisDb, OrbisStore};
use orbis_types::classical_view::{ClassicalKind, ClassicalQuery, ClassicalSort, WorkRow};
use orbis_types::library_query::{GroupRow, Listing};
use orbis_types::{Credit, CreditRole, Movement, StoreWrite, Track, Work};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn track(id: &str, title: &str, artist: &str, album: &str, genre: &str, duration: f64) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: (id == "local-1").then(|| PathBuf::from("/covers/1.jpg")),
        audio_path: format!("/x/{id}.flac").into(),
    }
}

struct Lib {
    db: OrbisDb,
    store: OrbisStore,
    raw: rusqlite::Connection,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Beethoven's 5th in two recordings (Karajan over two discs, Abbado), two nocturnes by title only, and a jazz track.
fn lib(tag: &str) -> Lib {
    let dir = std::env::temp_dir().join(format!("orbis-classical-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks = vec![
        track("local-0", "I. Allegro", "Karajan", "Beethoven - CD 1", "Classical", 100.0),
        track("local-1", "II. Andante", "Karajan", "Beethoven - CD 2", "Classical", 200.0),
        track("local-2", "I. Allegro", "Abbado", "Beethoven Live", "Classical", 90.0),
        track("local-3", "Nocturne (Remaster)", "Frédéric Chopin", "Night", "Classical", 300.0),
        track("local-4", "Nocturne [Live]", "Cziffra", "Paris", "Classical", 310.0),
        track("local-5", "Blue Train", "Miles", "Jazz", "Jazz", 400.0),
    ];
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();
    let work = Work { id: "w5".into(), title: "Symphony No. 5".into(), composer: "Ludwig van Beethoven".into(), catalog_no: Some("Op. 67".into()) };
    let movement = |track_id: &str, index| Movement { work_id: "w5".into(), index, title: "m".into(), track_id: track_id.into() };
    db.save_work(work, vec![movement("local-0", 1), movement("local-1", 2), movement("local-2", 1)]).unwrap();
    let credit = |track_id: &str, person: &str| Credit { track_id: track_id.into(), person: person.into(), role: CreditRole::Composer };
    db.save_credits_batch(vec![credit("local-3", "Frédéric Chopin")]).unwrap();
    Lib { db, store, raw, dir }
}

fn pages<T>(l: &Lib, listing: Listing, page: impl Fn(&OrbisStore, orbis_types::library_query::ListingId, u64) -> Vec<T>) -> Vec<T> {
    let info = l.store.open_listing(&listing).unwrap();
    let rows: Vec<T> = (0..).map(|p| page(&l.store, info.id, p)).take_while(|rows| !rows.is_empty()).flatten().collect();
    assert_eq!(rows.len() as u64, info.total);
    rows
}

fn composers(l: &Lib, q: &ClassicalQuery) -> Vec<GroupRow> {
    pages(l, Listing::Composers(q.clone()), |s, id, p| s.group_page(id, p).unwrap())
}

fn works(l: &Lib, q: &ClassicalQuery) -> Vec<WorkRow> {
    pages(l, Listing::Compositions(q.clone()), |s, id, p| s.work_page(id, p).unwrap())
}

#[test]
fn composers_come_from_credits_work_composers_and_artists() {
    let l = lib("composers");
    let q = ClassicalQuery::default();
    let rows = composers(&l, &q);
    let shown: Vec<_> = rows.iter().map(|g| (g.name.as_str(), g.track_count, g.lead_id.as_str())).collect();
    assert_eq!(shown, [("Cziffra", 1, "local-4"), ("Frédéric Chopin", 1, "local-3"), ("Ludwig van Beethoven", 3, "local-1")]);
    let by_count = composers(&l, &ClassicalQuery { sort: ClassicalSort::ByCount, ..q.clone() });
    assert_eq!(by_count[0].name, "Ludwig van Beethoven");
    assert_eq!(composers(&l, &ClassicalQuery { classical_only: false, ..q.clone() }).len(), 4, "the jazz artist counts when everything shows");
    assert_eq!(composers(&l, &ClassicalQuery { filter: " BEET ".into(), ..q.clone() }).len(), 1);
    let group = l.store.classical_group(ClassicalKind::Composer, &q, "ludwig van beethoven").unwrap().tracks;
    assert_eq!(group.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["local-0", "local-1", "local-2"]);
}

#[test]
fn works_group_recordings_and_titles() {
    let l = lib("works");
    let rows = works(&l, &ClassicalQuery::default());
    let shown: Vec<_> =
        rows.iter().map(|w| (w.key.as_str(), w.title.as_str(), w.composer.as_str(), w.catalog.as_str(), w.track_count, w.recording_count)).collect();
    assert_eq!(shown, [("nocturne", "Nocturne", "Frédéric Chopin", "", 2, 2), ("work:w5", "Symphony No. 5", "Ludwig van Beethoven", "Op. 67", 3, 2)]);
    assert_eq!((rows[1].duration, rows[1].lead_id.as_str()), (300.0, "local-1"), "a work lasts its first recording: both discs of Karajan");
    for (filter, want) in [("op 67", 1), ("abbado", 1), ("symphony", 1), ("nocturne", 1), ("zzz", 0)] {
        assert_eq!(works(&l, &ClassicalQuery { filter: filter.into(), ..Default::default() }).len(), want, "{filter}");
    }
    let rank = |q: &ClassicalQuery, key: &str| l.store.classical_group(ClassicalKind::Composition, q, key).unwrap().rank;
    let by_count = ClassicalQuery { sort: ClassicalSort::ByCount, ..Default::default() };
    assert_eq!(
        (rank(&ClassicalQuery::default(), "nocturne"), rank(&ClassicalQuery::default(), "work:w5"), rank(&ClassicalQuery::default(), "gone")),
        (Some(0), Some(1), None)
    );
    assert_eq!((rank(&by_count, "nocturne"), rank(&by_count, "work:w5")), (Some(0), Some(1)), "two recordings each: by title");
    let liked = ClassicalQuery { fav_only: true, liked_works: vec!["work:w5".into()], ..Default::default() };
    assert_eq!(works(&l, &liked).len(), 1, "a favourited work passes without a liked track");
}

#[test]
fn fills_follow_the_lists() {
    let l = lib("fills");
    let ids = |rows: Vec<crate::queue_store::QueueEntry>| l.db.ids_for_rows(&rows.iter().map(|e| e.row).collect::<Vec<_>>()).unwrap();
    let q = ClassicalQuery::default();
    assert_eq!(ids(l.db.fill_queue_composers(&q, None, |_| true).unwrap()), ["local-4", "local-3", "local-0", "local-1", "local-2"]);
    assert_eq!(ids(l.db.fill_queue_composers(&q, Some("ludwig van beethoven"), |_| true).unwrap()), ["local-0", "local-1", "local-2"]);
    let none = BTreeMap::new();
    assert_eq!(
        ids(l.db.fill_queue_compositions(&q, &none, None, None, |_| true).unwrap()),
        ["local-3", "local-0", "local-1"],
        "first recording: movements in order"
    );
    assert_eq!(ids(l.db.fill_queue_compositions(&q, &none, None, Some("nocturne"), |_| true).unwrap()), ["local-3"]);
    let pinned = BTreeMap::from([("work:w5".to_string(), "beethoven live|abbado".to_string()), ("nocturne".to_string(), "gone".to_string())]);
    assert_eq!(ids(l.db.fill_queue_compositions(&q, &pinned, None, None, |_| true).unwrap()), ["local-3", "local-2"], "a pin leads; a stale pin falls back");
}

#[test]
fn a_new_credit_moves_the_track_to_its_composer() {
    let l = lib("refresh");
    let credit = Credit { track_id: "local-4".into(), person: "Franz Liszt".into(), role: CreditRole::Composer };
    l.db.save_credits_batch(vec![credit]).unwrap();
    let names: Vec<_> = composers(&l, &ClassicalQuery::default()).into_iter().map(|g| g.name).collect();
    assert_eq!(names, ["Franz Liszt", "Frédéric Chopin", "Ludwig van Beethoven"]);
}

/// Every statement of both listings, under every variant of the query: none reads `tracks` row by row (the local rule's
/// one-off subquery over `t2` is not per row; the lookups by primary key and `lib_order` are searches).
#[test]
fn no_statement_scans_tracks() {
    let l = lib("plan");
    l.raw.execute_batch("ANALYZE").unwrap();
    let variants = [
        ClassicalQuery::default(),
        ClassicalQuery { sort: ClassicalSort::ByCount, ..Default::default() },
        ClassicalQuery { classical_only: false, focus_lossless: true, focus_hires: true, ..Default::default() },
        ClassicalQuery { fav_only: true, liked_works: vec!["work:w5".into()], filter: "op 67".into(), ..Default::default() },
    ];
    for q in &variants {
        for sql in composers::statements(q).into_iter().chain(compositions::statements(q)) {
            let mut stmt = l.raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                let table = detail.strip_prefix("SCAN ").and_then(|d| d.split_whitespace().next()).unwrap_or("");
                assert!(!["t", "f", "tracks", "x"].contains(&table) && !detail.contains("FOR GROUP BY"), "{detail}\n{sql}");
            }
        }
        for kind in [ClassicalKind::Composer, ClassicalKind::Composition] {
            let sql = format!("EXPLAIN QUERY PLAN {}", super::classical::group_ids_sql(kind, q));
            let mut stmt = l.raw.prepare(&sql).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                assert!(!detail.starts_with("SCAN t ") && !detail.starts_with("SCAN c") && !detail.contains("FOR GROUP BY"), "{detail}\n{sql}");
            }
        }
    }
}
