use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::{StoreWrite, Track};
use std::{fs, path::Path, path::PathBuf, time::Instant};

struct Xorshift(u64);
impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const VI: [&str; 6] = ["Nguyễn Văn", "Trần Thị", "Lê Hoàng", "Phạm Đức", "Đặng Thùy", "Bùi Ánh"];

fn is_offline(i: usize) -> bool {
    i.is_multiple_of(50)
} // 2%

/// Builds `n` tracks in batches of 10_000; returns the offline count.
/// Online tracks need distinct paths (load shows each file once) that count as available without 1M real files:
/// under a mounted `/Volumes/<name>` only the volume root is checked; elsewhere each file is written.
pub(super) fn generate_library(db: &OrbisDb, n: usize, seed: u64, dir: &Path) -> usize {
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
                    id: format!("bench-{i}"),
                    title: format!("Track {i}"),
                    album,
                    artist,
                    genre,
                    duration: 180.0,
                    sample_rate: 44_100,
                    bit_depth: 16,
                    format: "FLAC".into(),
                    is_lossy: false,
                    is_dsd: false,
                    wave: vec![128; 8],
                    cover_path: None,
                    audio_path,
                }
            })
            .collect();
        db.store(StoreWrite::UserTracks(batch)).expect("save batch");
    }
    offline
}

pub(super) fn bench_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-bench-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn setup(tag: &str, n: usize) -> (PathBuf, OrbisStore, usize) {
    let dir = bench_dir(tag);
    let db = OrbisDb::open(&dir.join("db.sqlite")).expect("open writer");
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).expect("open store");
    let offline = generate_library(&db, n, 0x9E37_79B9_7F4A_7C15, &dir);
    (dir, store, offline)
}

fn p95(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[(ms.len() * 95 / 100).min(ms.len() - 1)]
}

pub(super) fn timed(runs: usize, mut f: impl FnMut()) -> f64 {
    p95((0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect())
}
