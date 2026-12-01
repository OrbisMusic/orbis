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
                let artist_no = rng.below(artists);
                let album_no = rng.below(albums);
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
