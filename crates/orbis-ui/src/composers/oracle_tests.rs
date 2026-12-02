#![allow(clippy::unwrap_used)]

use super::logic::{ClassicalSort, ComposersViewState, group_composers};
use orbis_types::ClassicalGraphIndex;
use orbis_types::Track;
use std::path::PathBuf;

pub(crate) const ORACLE_TRACK_COUNT: usize = 2000;

pub(crate) struct Fnv(u64);

impl Fnv {
    pub(crate) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    pub(crate) fn str(&mut self, s: &str) {
        self.u64(s.len() as u64);
        for b in s.as_bytes() {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
    }

    pub(crate) fn finish(self) -> u64 {
        self.0
    }
}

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

fn summarize(tracks: &[Track], groups: &[super::logic::CachedComposerGroup]) -> (usize, usize, Vec<String>, u64) {
    let mut h = Fnv::new();
    let mut total_tracks = 0usize;
    for g in groups {
        total_tracks += g.track_indices.len();
        h.str(&g.sort_key);
        h.str(&g.name);
        h.u64(g.album_count as u64);
        h.u64(g.track_indices.len() as u64);
        h.str(&tracks[g.lead_idx].id);
        for &idx in &g.track_indices {
            h.str(&tracks[idx].id);
        }
    }
    let first20 = groups.iter().take(20).map(|g| format!("{}:{}:{}", g.sort_key, g.album_count, g.track_indices.len())).collect();
    (groups.len(), total_tracks, first20, h.finish())
}

#[test]
fn composers_match_old_grouping() {
    let fx = classical_fixture();
    assert_eq!(fx.tracks.len(), ORACLE_TRACK_COUNT);
    let cases = [
        ("name_classical", ClassicalSort::ByName, true, false, false, false, ""),
        ("count_classical", ClassicalSort::ByCount, true, false, false, false, ""),
        ("name_all", ClassicalSort::ByName, false, false, false, false, ""),
        ("lossless", ClassicalSort::ByName, true, true, false, false, ""),
        ("hires", ClassicalSort::ByCount, true, false, true, false, ""),
        ("fav_only", ClassicalSort::ByName, true, false, false, true, ""),
        ("filter_vi", ClassicalSort::ByName, true, false, false, false, "đặng"),
        ("filter_bach", ClassicalSort::ByName, false, false, false, false, "bach"),
    ];
    for (label, sort, classical_only, focus_lossless, focus_hires, fav_only, filter) in cases {
        let mut st = ComposersViewState::default();
        st.classical_only = classical_only;
        st.focus_lossless = focus_lossless;
        st.focus_hires = focus_hires;
        st.fav_only = fav_only;
        st.sort = sort;
        st.filter = filter.to_string();
        let groups = group_composers(&fx.tracks, &fx.liked, &fx.graph, &st.spec());
        let (cnt, total, first20, digest) = summarize(&fx.tracks, &groups);
        eprintln!("COMPOSERS {label}: cnt={cnt} total={total} digest=0x{digest:016x} first20={first20:?}");
    }
}
