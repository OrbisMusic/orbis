use super::old_grid::artist_index_groups;
use super::state::{ArtistSort, artist_monogram, next_sort};
use orbis_types::Track;
use std::path::PathBuf;

fn mk(id: &str, artist: &str, album: &str, genre: &str, rate: u32, lossy: bool) -> Track {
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
        wave: vec![100; 8],
        cover_path: None,
        audio_path: PathBuf::from("a.flac"),
    }
}

#[test]
fn computes_editorial_monograms_for_single_multi_and_unicode_names() {
    assert_eq!(artist_monogram("Bond Quartet Official"), "BO");
    assert_eq!(artist_monogram("BONDshineOficial"), "BL");
    assert_eq!(artist_monogram("Elektronomia"), "EA");
    assert_eq!(artist_monogram("Elephant Parade"), "EP");
    assert_eq!(artist_monogram("hoangbao1707"), "H7");
    assert_eq!(artist_monogram("Đen Vâu"), "ĐV");
    assert_eq!(artist_monogram("A"), "A");
    assert_eq!(artist_monogram("   "), "?");
}

#[test]
fn merges_empty_artists_and_keeps_every_genre_and_the_best_quality() {
    let tracks = vec![
        mk("1", "", "Single", "Jazz", 44_100, false),
        mk("2", "   ", "Single 2", "Rock", 44_100, false),
        mk("3", "Unknown Artist", "Single 3", "Blues", 44_100, false),
        mk("4", "Polyglot", "P1", "Jazz", 44_100, false),
        mk("5", "Polyglot", "P2", "Rock", 44_100, false),
        mk("6", "Polyglot", "P3", "Blues", 44_100, false),
        mk("7", "Polyglot", "P4", "Classical", 44_100, false),
        mk("8", "Polyglot", "P5", "Ambient", 192_000, false),
    ];
    let grouped = artist_index_groups(&tracks);
    assert_eq!(grouped.len(), 2);
    let unknown = grouped.iter().find(|g| g.key == "unknown artist").expect("unknown merged");
    assert_eq!(unknown.name, "Unknown Artist");
    assert_eq!(unknown.tracks.len(), 3);

    let polyglot = grouped.iter().find(|g| g.key == "polyglot").expect("polyglot");
    assert_eq!(polyglot.genres.len(), 5, "one entry per genre");
    assert_eq!(polyglot.best_quality, (true, 192_000, 24));
}

#[test]
fn the_sort_button_visits_every_sort_once() {
    let mut seen = vec![ArtistSort::ByName];
    let mut s = next_sort(ArtistSort::ByName);
    while s != ArtistSort::ByName {
        seen.push(s);
        s = next_sort(s);
    }
    assert_eq!(seen.len(), 5);
}
