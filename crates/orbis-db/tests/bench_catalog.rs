//! Synthetic-library generator and on-demand `load_catalog` benchmark (Phase 1 baseline).
use orbis_db::OrbisStore;
use orbis_types::{Track, catalog_keys::artist_key};
use std::{fs, path::PathBuf, time::Instant};

struct Xorshift(u64);
impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

const VI: [&str; 6] = ["Nguyễn Văn", "Trần Thị", "Lê Hoàng", "Phạm Đức", "Đặng Thùy", "Bùi Ánh"];

fn is_offline(i: usize) -> bool { i % 50 == 0 } // 2%

/// Builds `n` tracks in batches of 10_000; returns the offline count.
/// Online tracks need distinct paths (load shows each file once) that count as available without 1M real files:
/// under a mounted `/Volumes/<name>` only the volume root is checked; elsewhere each file is written.
fn generate_library(store: &OrbisStore, n: usize, seed: u64, dir: &std::path::Path) -> usize {
    let mounted = fs::read_dir("/Volumes").ok().and_then(|mut d| d.find_map(|e| e.ok())).map(|e| e.path());
    let mut rng = Xorshift(seed | 1);
    let (albums, artists) = ((n / 12).max(1), (n / 120).max(1));
    let mut offline = 0;
    for start in (0..n).step_by(10_000) {
        let batch: Vec<Track> = (start..(start + 10_000).min(n))
            .map(|i| {
                // Each album belongs to one artist, so album and artist grids group like a real library.
                let album_no = rng.below(albums);
                let artist_no = album_no % artists;
                let vi = rng.below(10) == 0;
                let artist = if vi { format!("{} {artist_no}", VI[artist_no % VI.len()]) } else { format!("Artist {artist_no}") };
                let album = if rng.below(100) < 3 { "Local Library".to_string() } else { format!("Album {album_no}") };
                let genre = if rng.below(100) < 5 { "Lossless".to_string() } else { format!("Genre {}", rng.below(24)) };
                let audio_path = if is_offline(i) {
                    offline += 1;
                    PathBuf::from(format!("/Volumes/OrbisBenchNas/Music/{artist_no}/{i}.flac"))
                } else if let Some(root) = &mounted {
                    root.join(format!("OrbisBench-{}/{i}.flac", std::process::id()))
                } else {
                    let p = dir.join(format!("{i}.flac"));
                    fs::write(&p, b"x").unwrap();
                    p
                };
                Track {
                    id: format!("bench-{i}"), title: format!("Track {i}"), album, artist, genre,
                    duration: 180.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(),
                    is_lossy: false, is_dsd: false, wave: vec![128; 8], cover_path: None, audio_path,
                }
            })
            .collect();
        store.save_user_tracks(&batch).expect("save batch");
    }
    offline
}

fn bench_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-bench-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup(tag: &str, n: usize) -> (PathBuf, OrbisStore, usize) {
    let dir = bench_dir(tag);
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).expect("open store");
    let offline = generate_library(&store, n, 0x9E37_79B9_7F4A_7C15, &dir);
    (dir, store, offline)
}

#[test]
fn generator_smoke() {
    let n = 2_000;
    let (dir, store, offline) = setup("smoke", n);
    let (tracks, _) = store.load_catalog();
    assert_eq!(tracks.len(), n - offline);
    assert!(tracks.iter().all(|t| !artist_key(&t.artist).is_empty()));
    let _ = fs::remove_dir_all(dir);
}

#[test]
#[ignore]
fn bench_load_catalog_1m() {
    let n = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let (dir, store, offline) = setup("1m", n);
    let t = Instant::now();
    let (tracks, _) = store.load_catalog();
    let load_ms = t.elapsed().as_millis();
    let heap: usize = tracks.iter().map(|t| t.id.len() + t.title.len() + t.album.len() + t.artist.len() + t.genre.len() + t.format.len() + t.wave.len()).sum();
    println!("load_ms={load_ms} tracks={} offline={offline} approx_heap_mb={}", tracks.len(), heap / 1_000_000);
    assert_eq!(tracks.len(), n - offline);
    let _ = fs::remove_dir_all(dir);
}

/// Upgrade cost: 1M legacy payloads only in `user_tracks`, then time `migrate_catalog` (a background thread in the app).
#[test]
#[ignore]
fn bench_migrate_1m() {
    let n = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let dir = bench_dir("migrate");
    let db = dir.join("db.sqlite");
    drop(OrbisStore::open(&db, dir.clone()).expect("create schema"));
    let mut conn = rusqlite::Connection::open(&db).unwrap();
    for start in (0..n).step_by(10_000) {
        let tx = conn.transaction().unwrap();
        {
            let mut stmt = tx.prepare_cached("INSERT INTO user_tracks (id, payload) VALUES (?1, ?2)").unwrap();
            for i in start..(start + 10_000).min(n) {
                let t = Track {
                    id: format!("bench-{i}"), title: format!("Track {i}"), album: format!("Album {}", i / 12),
                    artist: format!("Artist {}", i / 120), genre: format!("Genre {}", i % 24), duration: 180.0,
                    sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false,
                    wave: vec![128; 8], cover_path: None, audio_path: PathBuf::from(format!("/music/{i}.flac")),
                };
                stmt.execute(rusqlite::params![t.id, serde_json::to_string(&t).unwrap()]).unwrap();
            }
        }
        tx.commit().unwrap();
    }
    drop(conn);
    let store = OrbisStore::open(&db, dir.clone()).expect("open store");
    let t = Instant::now();
    store.migrate_catalog().expect("migrate");
    println!("migrate_ms={} rows={n}", t.elapsed().as_millis());
    let _ = fs::remove_dir_all(dir);
}

fn p95(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[(ms.len() * 95 / 100).min(ms.len() - 1)]
}

fn timed(runs: usize, mut f: impl FnMut()) -> f64 {
    p95((0..runs).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).collect())
}

/// Spec budgets on 1M tracks: any page query (count + first 100 ids) and grid window ≤ 100 ms p95, a track's
/// position ≤ 50 ms. Run by hand: `cargo test -p orbis-db --release --test bench_catalog -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_queries_1m() {
    use orbis_types::library_query::{GroupKind, LibraryQuery, QuerySort};
    let n = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let dir = bench_dir("queries");
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).expect("open store");
    generate_library(&store, n, 0xC0FFEE, &dir);
    let shown = store.load_catalog().0;
    store.sync_display(&shown).expect("sync display");
    let mut session = orbis_db::PersistedSession::default();
    session.liked = shown.iter().step_by((shown.len() / 5_000).max(1)).map(|t| t.id.clone()).collect();
    for (i, t) in shown.iter().enumerate().step_by((shown.len() / 100_000).max(1)) {
        session.play_counts.insert(t.id.clone(), (i % 9 + 1) as u32);
        if i % 5 == 0 { session.ratings.insert(format!("t:{}", t.id), (i % 5 + 1) as u8); }
    }
    store.save_session(&session).expect("save session");

    let probe = &shown[shown.len() / 2];
    let filters: Vec<(&str, LibraryQuery)> = vec![
        ("all", LibraryQuery::default()),
        ("artist", LibraryQuery { artist_key: Some(orbis_types::catalog_keys::artist_key(&probe.artist)), ..Default::default() }),
        ("album", LibraryQuery { album_key: Some(probe.cluster_key()), ..Default::default() }),
        ("genre", LibraryQuery { focus_genre: Some("Genre 3".into()), ..Default::default() }),
        ("liked", LibraryQuery { liked_only: true, ..Default::default() }),
        ("rating", LibraryQuery { min_rating: 3, ..Default::default() }),
        ("title love", LibraryQuery { title_q: "track 12".into(), ..Default::default() }),
        ("title lo", LibraryQuery { title_q: "12".into(), ..Default::default() }),
    ];
    let sorts = [QuerySort::Index, QuerySort::Title, QuerySort::Duration, QuerySort::Artist, QuerySort::Album, QuerySort::Format,
                 QuerySort::Genre, QuerySort::Rating, QuerySort::Plays];
    let mut worst = 0.0_f64;
    for (name, base) in &filters {
        for sort in sorts {
            for asc in [true, false] {
                let q = LibraryQuery { sort, asc, ..base.clone() };
                let ms = timed(20, || { store.query_count(&q).unwrap(); store.query_ids(&q, 0, 100).unwrap(); });
                println!("page {name} {sort:?} asc={asc}: p95 {ms:.1} ms");
                worst = worst.max(ms);
            }
        }
    }
    let q = LibraryQuery { sort: QuerySort::Title, ..Default::default() };
    let pos = timed(20, || { store.query_position(&q, &probe.id).unwrap(); });
    println!("position: p95 {pos:.1} ms");
    let mut grid_worst = 0.0_f64;
    for kind in [GroupKind::Album, GroupKind::Artist, GroupKind::Genre] {
        let ms = timed(20, || { store.query_group_count(kind).unwrap(); store.query_groups(kind, 0, 200).unwrap(); });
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
    let entries = || (0..n).map(|i| QueueEntry::new(format!("local-{i:016x}"), 180.0)).collect::<Vec<_>>();
    let mut q = QueueModel::default();
    let replace = timed(1, || { q.replace(entries(), None); });
    let mut shuffled = QueueModel::default();
    let shuffle = timed(1, || { shuffled.replace(entries(), Some((n / 2, 0xC0FFEE))); });
    let move_ms = timed(5, || q.move_row(2, 3));
    let insert_ms = timed(5, || q.insert_next(QueueEntry::new("x", 1.0), 1));
    let remove_ms = timed(5, || q.remove_rows(&[2]));
    let shuffled_edit = timed(5, || shuffled.remove_rows(&[2]));
    let dedupe_ms = timed(3, || { q.dedupe_from(0); });
    let window_ms = timed(20, || { std::hint::black_box(q.window(n / 2, 50)); });
    let remaining_ms = timed(20, || { std::hint::black_box(q.remaining_secs(1)); });
    let dir = bench_dir("queue");
    let conn = orbis_db::open_rw_connection(&dir.join("db.sqlite")).expect("db");
    let save_ms = timed(1, || orbis_db::QueueStore::save(&conn, &q, 0).expect("save"));
    println!("replace {replace:.0} shuffle {shuffle:.0} move {move_ms:.1} insert {insert_ms:.1} remove {remove_ms:.1} \
              shuffled-remove {shuffled_edit:.1} dedupe {dedupe_ms:.1} window {window_ms:.2} remaining {remaining_ms:.1} save {save_ms:.0} (ms)");
    let _ = fs::remove_dir_all(&dir);
    for (name, ms, budget) in [("move", move_ms, 500.0), ("insert", insert_ms, 500.0), ("remove", remove_ms, 500.0),
        ("shuffled remove", shuffled_edit, 500.0), ("dedupe", dedupe_ms, 500.0), ("window", window_ms, 5.0), ("remaining", remaining_ms, 100.0)] {
        assert!(ms <= budget, "{name} p95 {ms:.1} ms > {budget} ms");
    }
}
