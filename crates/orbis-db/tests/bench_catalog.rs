#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::field_reassign_with_default)]
//! Synthetic-library generator and the catalog's page-query benchmark.
#[path = "bench_catalog/library_gen.rs"]
mod library_gen;

use library_gen::{bench_dir, generate_library, setup, timed};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::StoreWrite;
use orbis_types::catalog_keys::artist_key;
use std::fs;

#[test]
fn generator_smoke() {
    let n = 2_000;
    let (dir, store, offline) = setup("smoke", n);
    assert_eq!(store.library_facets().unwrap().total as usize, n - offline, "each save shows its rows at once");
    let _ = fs::remove_dir_all(dir);
}

/// The ids the library shows, in "#" order (a benchmark's fixture: the app never holds them all).
fn shown_ids(dir: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(dir.join("db.sqlite")).unwrap();
    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE visible = 1 ORDER BY lib_order").unwrap();
    stmt.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// Spec budgets on 1M tracks: any page query (count + first 100 ids) and grid window ≤ 100 ms p95, a track's
/// position ≤ 50 ms. Run by hand: `cargo test -p orbis-db --release --test bench_catalog -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_queries_1m() {
    use orbis_types::library_query::{GroupKind, LibraryQuery, Listing, QuerySort};
    let n = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let dir = bench_dir("queries");
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open writer");
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).expect("open store");
    generate_library(&db, n, 0xC0FFEE, &dir);
    let shown = shown_ids(&dir);
    let mut session = orbis_types::PersistedSession::default();
    session.liked = shown.iter().step_by((shown.len() / 5_000).max(1)).cloned().collect();
    for (i, id) in shown.iter().enumerate().step_by((shown.len() / 100_000).max(1)) {
        session.play_counts.insert(id.clone(), (i % 9 + 1) as u32);
        if i % 5 == 0 {
            session.ratings.insert(format!("t:{id}"), (i % 5 + 1) as u8);
        }
    }
    db.store(StoreWrite::Session(Box::new(session))).expect("save session");

    let probe = store.rows(&shown[shown.len() / 2..=shown.len() / 2]).unwrap().remove(0);
    let filters: Vec<(&str, LibraryQuery)> = vec![
        ("all", LibraryQuery::default()),
        ("artist", LibraryQuery { artist_key: Some(artist_key(&probe.artist)), ..Default::default() }),
        ("album", LibraryQuery { album_key: Some(probe.cluster_key()), ..Default::default() }),
        ("genre", LibraryQuery { focus_genre: Some("Genre 3".into()), ..Default::default() }),
        ("liked", LibraryQuery { liked_only: true, ..Default::default() }),
        ("rating", LibraryQuery { min_rating: 3, ..Default::default() }),
        ("title love", LibraryQuery { title_q: "track 12".into(), ..Default::default() }),
        ("title lo", LibraryQuery { title_q: "12".into(), ..Default::default() }),
    ];
    let sorts = [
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
    let mut worst = 0.0_f64;
    for (name, base) in &filters {
        for sort in sorts {
            for asc in [true, false] {
                let q = LibraryQuery { sort, asc, ..base.clone() };
                let ms = timed(20, || {
                    let id = store.open_listing(&Listing::Tracks(q.clone())).unwrap().id;
                    store.track_page(id, 0).unwrap();
                });
                println!("page {name} {sort:?} asc={asc}: p95 {ms:.1} ms");
                worst = worst.max(ms);
            }
        }
    }
    let q = LibraryQuery { sort: QuerySort::Title, ..Default::default() };
    let pos = timed(20, || {
        store.query_position(&q, &probe.id).unwrap();
    });
    println!("position: p95 {pos:.1} ms");
    let mut grid_worst = 0.0_f64;
    for kind in [GroupKind::Album, GroupKind::Artist, GroupKind::Genre] {
        let ms = timed(20, || {
            let id = store.open_listing(&Listing::Groups(kind)).unwrap().id;
            store.group_page(id, 0).unwrap();
        });
        println!("grid {kind:?}: p95 {ms:.1} ms");
        grid_worst = grid_worst.max(ms);
    }
    let _ = fs::remove_dir_all(&dir);
    assert!(worst <= 100.0, "page query p95 {worst:.1} ms > 100 ms");
    assert!(pos <= 50.0, "position p95 {pos:.1} ms > 50 ms");
    assert!(grid_worst <= 100.0, "grid p95 {grid_worst:.1} ms > 100 ms");
}

/// Queue budgets on 1M queued tracks (plan Phase 3): edits near the head ≤ 500 ms, window/id_at ≤ 5 ms,
/// remaining time ≤ 100 ms; the background save is timed and printed. Run by hand with --release --ignored.
#[test]
#[ignore]
fn bench_queue_1m() {
    use orbis_db::queue_store::{QueueEntry, QueueModel};
    let n: u64 = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let entries = || (0..n).map(|i| QueueEntry::new(i as i64, 180.0)).collect::<Vec<_>>();
    let mut q = QueueModel::default();
    let replace = timed(1, || {
        q.replace(entries(), None);
    });
    let mut shuffled = QueueModel::default();
    let shuffle = timed(1, || {
        shuffled.replace(entries(), Some((n / 2, 0xC0FFEE)));
    });
    let move_ms = timed(5, || q.move_row(2, 3));
    let insert_ms = timed(5, || q.insert_next(QueueEntry::new(-1, 1.0), 1));
    let remove_ms = timed(5, || q.remove_rows(&[2]));
    let shuffled_edit = timed(5, || shuffled.remove_rows(&[2]));
    let dedupe_ms = timed(3, || {
        q.dedupe_from(0);
    });
    let window_ms = timed(20, || {
        std::hint::black_box(q.window(n / 2, 50));
    });
    let remaining_ms = timed(20, || {
        std::hint::black_box(q.remaining_secs(1));
    });
    let dir = bench_dir("queue");
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("db");
    let saved = std::sync::Arc::new(q.persist_copy());
    let save_ms = timed(1, || db.save_queue(saved.clone(), 0, db.restore_epoch()).expect("save"));
    println!(
        "replace {replace:.0} shuffle {shuffle:.0} move {move_ms:.1} insert {insert_ms:.1} remove {remove_ms:.1} \
              shuffled-remove {shuffled_edit:.1} dedupe {dedupe_ms:.1} window {window_ms:.2} remaining {remaining_ms:.1} save {save_ms:.0} (ms)"
    );
    let _ = fs::remove_dir_all(&dir);
    for (name, ms, budget) in [
        ("move", move_ms, 500.0),
        ("insert", insert_ms, 500.0),
        ("remove", remove_ms, 500.0),
        ("shuffled remove", shuffled_edit, 500.0),
        ("dedupe", dedupe_ms, 500.0),
        ("window", window_ms, 5.0),
        ("remaining", remaining_ms, 100.0),
    ] {
        assert!(ms <= budget, "{name} p95 {ms:.1} ms > {budget} ms");
    }
}
