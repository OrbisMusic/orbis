use super::state::{ArtistIndexGroup, ArtistSort, artist_index_groups, artist_monogram, filter_and_sort_artists, visible_artist_track_ids};
use crate::rating::Ratings;
use orbis_types::Track;
use std::path::PathBuf;

/// The groups `filter_and_sort_artists` keeps, in its order.
fn sorted<'a>(
    groups: &'a [ArtistIndexGroup],
    tracks: &[Track],
    liked: &[String],
    fav: bool,
    q: &str,
    sort: ArtistSort,
    r: &Ratings,
) -> Vec<&'a ArtistIndexGroup> {
    filter_and_sort_artists(groups, tracks, liked, fav, q, sort, r).into_iter().map(|i| &groups[i]).collect()
}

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
fn groups_filters_and_sorts_artists_deterministically() {
    let tracks = vec![
        mk("1", "Zeta Trio", "Dawn", "Jazz", 44_100, true),
        mk("2", "Alpha Ensemble", "Pulse", "Jazz", 96_000, false),
        mk("3", "alpha ensemble", "Echo", "Jazz", 96_000, false),
        mk("4", "Alpha Ensemble", "Echo", "Jazz", 96_000, false),
        mk("5", "Beta Band", "A1", "Rock", 48_000, false),
        mk("6", "Beta Band", "A2", "Rock", 48_000, false),
        mk("7", "Beta Band", "A3", "Rock", 48_000, false),
    ];
    let grouped = artist_index_groups(&tracks);
    assert_eq!(grouped.len(), 3);

    let by_name = sorted(&grouped, &tracks, &[], false, "", ArtistSort::ByName, &Ratings::new());
    assert_eq!(by_name[0].name, "Alpha Ensemble");
    assert_eq!(by_name[0].album_count, 2);
    assert_eq!(by_name[0].tracks.len(), 3);

    let by_albums = sorted(&grouped, &tracks, &[], false, "", ArtistSort::ByAlbums, &Ratings::new());
    assert_eq!(by_albums[0].name, "Beta Band");
    assert_eq!(by_albums[1].name, "Alpha Ensemble");

    let by_tracks = sorted(&grouped, &tracks, &[], false, "", ArtistSort::ByTracks, &Ratings::new());
    assert_eq!(by_tracks[0].name, "Beta Band");
    assert_eq!(by_tracks[1].name, "Alpha Ensemble");

    let fav = sorted(&grouped, &tracks, &["1".into()], true, "", ArtistSort::ByName, &Ratings::new());
    assert_eq!(fav.len(), 1);
    assert_eq!(fav[0].name, "Zeta Trio");

    let by_fmt = sorted(&grouped, &tracks, &[], false, "", ArtistSort::ByFormat, &Ratings::new());
    assert_eq!(by_fmt[0].name, "Alpha Ensemble");

    let query = sorted(&grouped, &tracks, &[], false, "dawn", ArtistSort::ByTracks, &Ratings::new());
    assert_eq!(query.len(), 1);
    assert_eq!(query[0].name, "Zeta Trio");
}

#[test]
fn merges_empty_artists_matches_fifth_genre_and_collects_visible_ids() {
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

    let fifth = sorted(&grouped, &tracks, &[], false, "ambient", ArtistSort::ByName, &Ratings::new());
    assert_eq!(fifth.len(), 1);
    assert_eq!(fifth[0].name, "Polyglot");
    assert_eq!(fifth[0].best_quality, (true, 192_000, 24));

    let order = filter_and_sort_artists(&grouped, &tracks, &[], false, "ambient", ArtistSort::ByName, &Ratings::new());
    assert_eq!(visible_artist_track_ids(&grouped, &order, &tracks), vec!["4", "5", "6", "7", "8"]);
}

#[test]
fn sorts_artists_by_rating_with_unrated_last() {
    let tracks = vec![mk("1", "Alpha", "A", "Jazz", 44_100, true), mk("2", "Beta", "B", "Jazz", 44_100, true), mk("3", "Gamma", "C", "Jazz", 44_100, true)];
    let grouped = artist_index_groups(&tracks);
    let ratings: Ratings = [(crate::rating::artist_key("gamma"), 4), (crate::rating::artist_key("beta"), 1)].into_iter().collect();
    let sorted = sorted(&grouped, &tracks, &[], false, "", ArtistSort::ByRating, &ratings);
    assert_eq!(sorted.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Gamma", "Beta", "Alpha"]);
}
