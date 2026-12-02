//! On-demand timings of the library builds a page waits for, on a synthetic library (default 1M tracks).
//! Ignored by default; run it in release yourself:
//!   ORBIS_BENCH_N=1000000 cargo test -p orbis-ui --release --lib scale_bench -- --ignored --nocapture
//! Each line is one build: the time it takes on the UI thread when its cache misses (catalog edit, filter, sort).

use crate::artists::state::{ArtistSort, artist_index_groups, filter_sorted_artists, sort_artists};
use crate::library_logic::{GenreSort, album_index_groups, genre_index_groups};
use crate::rating::Ratings;
use crate::tracks::{TrackSortColumn, TracksViewState};
use orbis_types::Track;
use std::time::Instant;

fn library(n: usize) -> Vec<Track> {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move |m: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % m as u64) as usize
    };
    let (albums, artists) = ((n / 12).max(1), (n / 120).max(1));
    (0..n)
        .map(|i| {
            let album = next(albums);
            Track {
                id: format!("local-{i}"),
                title: format!("Track {i} {}", next(1000)),
                album: format!("Album {album}"),
                artist: format!("Artist {}", album % artists),
                genre: format!("Genre {}", next(24)),
                duration: 200.0,
                sample_rate: [44_100, 96_000][next(2)],
                bit_depth: 24,
                format: "FLAC".into(),
                is_lossy: false,
                is_dsd: false,
                wave: Vec::new(),
                cover_path: None,
                audio_path: format!("/m/{i}.flac").into(),
            }
        })
        .collect()
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let at = Instant::now();
    let v = f();
    println!("{label:<44} {:>8.1} ms", at.elapsed().as_secs_f64() * 1e3);
    v
}

#[test]
#[ignore = "benchmark: run in release with --ignored --nocapture"]
fn scale_bench() {
    let n = std::env::var("ORBIS_BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let tracks = time("generate library", || library(n));
    println!("-- {n} tracks");
    let liked: Vec<String> = tracks.iter().step_by(50).map(|t| t.id.clone()).collect();
    let (ratings, plays) = (Ratings::new(), Default::default());

    // Catalog edits regroup these on the UI thread.
    let artists = time("artist_index_groups", || artist_index_groups(&tracks));
    time("album_index_groups", || album_index_groups(&tracks));
    time("genre_index_groups", || genre_index_groups(&tracks, GenreSort::default(), false));
    let graph = Default::default();
    time("group_composers (all)", || {
        let mut st = crate::composers::logic::ComposersViewState::default();
        st.classical_only = false;
        crate::composers::logic::group_composers(&tracks, &liked, &graph, &st.spec())
    });
    time("group_compositions (all)", || {
        let mut st = crate::compositions::CompositionsViewState::default();
        st.classical_only = false;
        crate::compositions::logic::group_compositions(&tracks, &liked, &[], &graph, &st.spec())
    });

    // Artists: a sort change, then a filter keystroke.
    let sorted = time("sort_artists (by name)", || sort_artists(&artists, ArtistSort::ByName, &ratings));
    time("filter_sorted_artists (\"album 1\")", || filter_sorted_artists(&artists, &sorted, &tracks, &liked, false, "album 1"));

    // Track table: these run on a worker above 20k tracks; the page keeps its rows meanwhile.
    let mut table = TracksViewState::default();
    time("table rows (default sort)", || table.visible_indices(&tracks, 1, &liked, &ratings, &plays));
    table.sort_col = TrackSortColumn::Artist;
    time("table rows (sort by artist)", || table.visible_indices(&tracks, 1, &liked, &ratings, &plays));
    table.title_query = "track 12".into();
    time("table rows (title filter)", || table.visible_indices(&tracks, 1, &liked, &ratings, &plays));

    time("offline search (\"artist 7\")", || crate::search::cache::offline_matches(&tracks, &[], "artist 7"));
    let biggest = artists.iter().max_by_key(|g| g.tracks.len()).expect("artists");
    time("artist detail page", || crate::detail_page::build_detail_page(&tracks, &biggest.tracks, |_| false));
}
