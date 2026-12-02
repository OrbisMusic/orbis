//! The classical oracle's library: 2,000 tracks with composers, works, movements, recordings, likes and a mix of
//! formats, written to a real catalog so the SQL listings can be compared with the pages' former in-memory grouping.
#![allow(clippy::unwrap_used)]

use orbis_control::db::{OrbisDb, OrbisStore};
use orbis_types::{ClassicalGraphIndex, Credit, CreditRole, Movement, PersistedSession, StoreWrite, Track, Work};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) const ORACLE_TRACK_COUNT: usize = 2000;

pub(crate) struct ClassicalFixture {
    pub tracks: Vec<Track>,
    pub graph: ClassicalGraphIndex,
    pub liked: Vec<String>,
    pub liked_works: Vec<String>,
}

pub(crate) fn classical_fixture() -> ClassicalFixture {
    const COMPOSERS: [&str; 12] = [
        "Ludwig van Beethoven",
        "Johann Sebastian Bach",
        "Wolfgang Amadeus Mozart",
        "Frédéric Chopin",
        "Antonio Vivaldi",
        "Claude Debussy",
        "Đặng Thái Sơn",
        "Tôn Thất Tiết",
        "Béla Bartók",
        "Arvo Pärt",
        "Unknown Artist",
        "Various Artists",
    ];
    const WORKS: [(&str, &str, &str, usize); 10] = [
        ("w-1", "Symphony No. 7 in A major", "Op. 92", 4),
        ("w-2", "Cello Suite No. 1", "BWV 1007", 6),
        ("w-3", "Symphony No. 40 in G minor", "K. 550", 4),
        ("w-4", "The Four Seasons: Spring", "RV 269", 3),
        ("w-5", "Piano Sonata No. 14", "Op. 27 No. 2", 3),
        ("w-6", "Clair de Lune", "L. 75", 2),
        ("w-7", "Tứ Đại Cảnh", "", 3),
        ("w-8", "Ngũ Cung", "Op. 12", 2),
        ("w-9", "Concerto for Orchestra", "Sz. 116", 5),
        ("w-10", "Spiegel im Spiegel", "", 2),
    ];
    const PERFORMERS: [(&str, &str); 6] = [
        ("Berlin Philharmonic", "Herbert von Karajan · Berlin Philharmonic"),
        ("Wiener Philharmoniker", "Claudio Abbado · Wiener Philharmoniker"),
        ("Pierre Fournier", "Pierre Fournier"),
        ("Đặng Thái Sơn", "Đặng Thái Sơn"),
        ("Martha Argerich", "Martha Argerich · Charles Dutoit"),
        ("Unknown", ""),
    ];
    const ALBUMS: [&str; 8] = [
        "Complete Symphonies - CD 1",
        "Complete Symphonies - CD 2",
        "The Ring (Disc 3)",
        "Late Cycles (1963)",
        "Solo Suites [Live]",
        "Local Library",
        "Paris Recital",
        "Budapest Recordings",
    ];
    const GENRES: [&str; 6] = ["Classical", "Baroque", "Chamber", "Jazz", "Nhạc Trẻ", ""];
    const FORMATS: [(&str, u32, u8, bool, bool); 5] = [
        ("FLAC", 44_100, 16, false, false),
        ("flac", 96_000, 24, false, false),
        ("MP3", 44_100, 16, true, false),
        ("DSF", 2_822_400, 1, false, true),
        ("WAV", 48_000, 24, false, false),
    ];
    const SOLO_TITLES: [&str; 8] = [
        "Nocturne in E-flat major (2009 Remaster)",
        "Nocturne in E-flat major [Live]",
        "Prélude in C minor (Official Audio).",
        "Track 01",
        "02",
        "Ngủ ngon",
        "Ångström Etude",
        "So What",
    ];

    let mut tracks = Vec::with_capacity(ORACLE_TRACK_COUNT);
    let mut graph = ClassicalGraphIndex::default();
    let mut liked = Vec::new();

    for i in 0..ORACLE_TRACK_COUNT {
        let id = if i % 20 == 0 { format!("seed-{i}") } else { format!("local-{i}") };
        let (format, sample_rate, bit_depth, is_lossy, is_dsd) = FORMATS[(i * 7 + 1) % FORMATS.len()];
        let (artist, perf) = PERFORMERS[(i * 3 + 1) % PERFORMERS.len()];
        let album = ALBUMS[(i / 7) % ALBUMS.len()];
        let is_work = i % 5 != 4;
        let (title, genre) = if is_work {
            let (wid, wtitle, wcat, mvt_cnt) = WORKS[i % WORKS.len()];
            let comp = COMPOSERS[(i % WORKS.len()) % COMPOSERS.len()];
            let mv = ((i * 3 + 1) % mvt_cnt) as u32 + 1;
            graph.work_by_track.insert(id.clone(), (wid.to_string(), wtitle.to_string(), comp.to_string()));
            graph.movement_idx_by_track.insert(id.clone(), mv);
            if !wcat.is_empty() {
                graph.catalog_by_work.insert(wid.to_string(), wcat.to_string());
            }
            if i % 4 != 0 {
                let mut comps = vec![comp.to_string()];
                if i % 19 == 0 {
                    comps.push(COMPOSERS[(i + 5) % 10].to_string());
                }
                graph.composers_by_track.insert(id.clone(), comps);
            }
            if !perf.is_empty() && i % 3 != 0 {
                graph.performers_by_track.insert(id.clone(), perf.split(" · ").map(str::to_string).collect());
            }
            if i % 6 != 0 {
                graph.year_by_track.insert(id.clone(), 1951 + (i % 70) as u16);
            }
            (format!("Mvt {mv}. Allegro ({})", i % 5), GENRES[i % 3])
        } else {
            (SOLO_TITLES[i % SOLO_TITLES.len()].to_string(), GENRES[(i * 5) % GENRES.len()])
        };
        if i % 11 == 0 {
            liked.push(id.clone());
        }
        tracks.push(Track {
            id,
            title,
            album: album.to_string(),
            artist: artist.to_string(),
            genre: genre.to_string(),
            duration: 90.0 + (i % 17) as f64 * 15.0,
            sample_rate,
            bit_depth,
            format: format.to_string(),
            is_lossy,
            is_dsd,
            wave: Vec::new(),
            cover_path: (i % 4 == 0).then(|| PathBuf::from(format!("/covers/{i}.jpg"))),
            audio_path: PathBuf::from(format!("/music/cd{}/{i:04}.flac", (i % 3) + 1)),
        });
    }

    let liked_works = vec!["work:w-1".to_string(), "work:w-7".to_string()];
    ClassicalFixture { tracks, graph, liked, liked_works }
}

/// The fixture in a catalog: tracks mirrored, likes saved, credits, works and movements written.
pub(crate) struct ClassicalLibrary {
    pub db: OrbisDb,
    pub store: OrbisStore,
    pub fx: ClassicalFixture,
    dir: PathBuf,
}

impl Drop for ClassicalLibrary {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub(crate) fn classical_library(tag: &str) -> ClassicalLibrary {
    let fx = classical_fixture();
    let dir = std::env::temp_dir().join(format!("orbis-ui-classical-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).unwrap();
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
    db.store(StoreWrite::UserTracks(fx.tracks.clone())).unwrap();
    db.sync_display(Arc::new(fx.tracks.clone())).unwrap();
    db.store(StoreWrite::Session(Box::new(PersistedSession { liked: fx.liked.clone(), ..Default::default() }))).unwrap();
    let mut movements: BTreeMap<&str, Vec<Movement>> = BTreeMap::new();
    for (track_id, (work_id, ..)) in &fx.graph.work_by_track {
        let index = fx.graph.movement_idx_by_track[track_id] as u16;
        movements.entry(work_id).or_default().push(Movement { work_id: work_id.clone(), index, title: "m".into(), track_id: track_id.clone() });
    }
    for (work_id, mvs) in movements {
        let (_, title, composer) = &fx.graph.work_by_track[&mvs[0].track_id];
        let work = Work { id: work_id.into(), title: title.clone(), composer: composer.clone(), catalog_no: fx.graph.catalog_by_work.get(work_id).cloned() };
        db.save_work(work, mvs).unwrap();
    }
    let credits: Vec<Credit> = fx
        .graph
        .composers_by_track
        .iter()
        .flat_map(|(id, names)| names.iter().map(|n| Credit { track_id: id.clone(), person: n.clone(), role: CreditRole::Composer }))
        .collect();
    for chunk in credits.chunks(4_000) {
        db.save_credits_batch(chunk.to_vec()).unwrap();
    }
    ClassicalLibrary { db, store, fx, dir }
}
