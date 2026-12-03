#![allow(clippy::unwrap_used)]

use super::old_grid::{artist_index_groups, filter_sorted, sort_artists, visible_track_ids};
use super::state::ArtistSort;
use crate::detail_page::build_detail_page;
use crate::library_view::artist_tracks_query;
use crate::rating::{Ratings, artist_key as rating_artist_key};
use crate::tracks::query_equivalence_tests::{Library, library_of, query_ids};
use orbis_types::artist_view::ArtistQuery;
use orbis_types::library_query::{GroupRow, Listing};
use orbis_types::{PersistedSession, Track};
use std::collections::HashSet;

const EXTRA_ARTISTS: [&str; 28] = [
    "Miles Davis & John Coltrane",
    "Đen & Min",
    "Sơn Tùng M-TP feat. Onionn",
    "Bùi Anh Tuấn, Hiền Hồ",
    "Daft Punk; Pharrell Williams",
    "Various Artists",
    "various artists",
    "  Various Artists  ",
    "",
    "   ",
    "Unknown Artist",
    "Đen Vâu",
    "đen vâu",
    "Mỹ Tâm",
    "Trịnh Công Sơn",
    "Hoàng Thùy Linh",
    "Ngọt",
    "Vũ.",
    "Hà Anh Tuấn",
    "Đặng Thùy",
    "Ánh",
    "Ếch",
    "Ångström",
    "Ωmega",
    "02 Freddie",
    "Bond Quartet Official",
    "Nils Frahm",
    "Elektronomia",
];

const EXTRA_ALBUMS: [&str; 8] = ["Đêm Nhạc Việt", "Kind of Blue (Remaster)", "Local Library", "", "Unknown Album", "Tâm Trạng", "Nhạc Trẻ 2", "Nocturne"];

const EXTRA_GENRES: [&str; 8] = ["Jazz", "V-Pop", "Lossless", "", "Lo-Fi", "Cải Lương", "EDM", "Jazz; Bossa Nova"];

const SORTS: [(&str, ArtistSort); 5] = [
    ("name", ArtistSort::ByName),
    ("albums", ArtistSort::ByAlbums),
    ("tracks", ArtistSort::ByTracks),
    ("format", ArtistSort::ByFormat),
    ("rating", ArtistSort::ByRating),
];

const FILTERS: [(&str, bool, &str); 9] = [
    ("all", false, ""),
    ("fav", true, ""),
    ("dat_ws", false, "  ĐẠT  "),
    ("various", false, "various"),
    ("multi", false, " & "),
    ("genre_jazz", false, "jazz"),
    ("album_nhac", false, "nhạc"),
    ("fav_viet", true, "đ"),
    ("empty_zzz", false, "zzzz-no-match"),
];

fn oracle_inputs() -> (Vec<Track>, Vec<String>, Ratings) {
    let mut tracks = crate::tracks::query_equivalence_tests::fixture(2_000);
    for (i, tr) in tracks.iter_mut().enumerate().skip(500) {
        tr.artist = EXTRA_ARTISTS[(i * 5) % EXTRA_ARTISTS.len()].into();
        tr.album = EXTRA_ALBUMS[(i * 11) % EXTRA_ALBUMS.len()].into();
        tr.genre = EXTRA_GENRES[(i * 13) % EXTRA_GENRES.len()].into();
        if i % 5 == 0 {
            tr.cover_path = None;
        }
    }
    let mut liked: Vec<String> = tracks.iter().step_by(7).map(|t| t.id.clone()).collect();
    liked.push("gone-offline".into());
    let mut ratings = Ratings::new();
    for (idx, name) in [
        ("miles davis", 5),
        ("đen vâu", 5),
        ("various artists", 4),
        ("miles davis & john coltrane", 4),
        ("mỹ tâm", 3),
        ("trịnh công sơn", 3),
        ("đạt", 2),
        ("nils frahm", 2),
        ("zeta", 1),
        ("unknown artist", 1),
    ] {
        ratings.insert(rating_artist_key(idx), name);
    }
    (tracks, liked, ratings)
}

fn oracle_library(tag: &str) -> (Library, Vec<String>, Ratings) {
    let (tracks, liked, ratings) = oracle_inputs();
    let session = PersistedSession { liked: liked.clone(), ratings: ratings.clone(), ..Default::default() };
    (library_of(tag, tracks, session), liked, ratings)
}

/// Every card of the listing, page by page, as the grid reads them.
fn sql_cards(lib: &Library, q: &ArtistQuery) -> Vec<GroupRow> {
    let info = lib.store.open_listing(&Listing::Artists(q.clone())).unwrap();
    let rows: Vec<GroupRow> = (0..).map(|p| lib.store.group_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
    assert_eq!(rows.len() as u64, info.total, "{q:?}: the count is the cards");
    rows
}

/// The grid for every sort and filter: the same artists in the same order with the same sizes and leads as the old
/// in-memory grouping, and each artist's tracks (what Play queues) in the old order.
#[test]
fn artists_match_old_grouping() {
    let (lib, liked, ratings) = oracle_library("artists-grid");
    let tracks = &lib.tracks;
    let groups = artist_index_groups(tracks);
    let keys: HashSet<&str> = groups.iter().map(|g| g.key.as_str()).collect();
    for multi in ["miles davis & john coltrane", "đen & min", "sơn tùng m-tp feat. onionn", "bùi anh tuấn, hiền hồ", "daft punk; pharrell williams"] {
        assert!(keys.contains(multi), "multi-artist key must not split: {multi}");
    }
    assert_eq!(groups.iter().map(|g| g.tracks.len()).sum::<usize>(), 2_000);

    for (sname, sort) in SORTS {
        let sorted = sort_artists(&groups, sort, &ratings);
        for (fname, fav_only, filter) in FILTERS {
            let order = filter_sorted(&groups, &sorted, tracks, &liked, fav_only, filter);
            let want: Vec<(String, String, u64, u64, String)> = order
                .iter()
                .map(|&i| {
                    let g = &groups[i];
                    (g.key.clone(), g.name.clone(), g.tracks.len() as u64, g.album_count as u64, tracks[g.lead].id.clone())
                })
                .collect();
            let cards = sql_cards(&lib, &ArtistQuery { fav_only, filter: filter.into(), sort, ..Default::default() });
            let got: Vec<_> = cards.iter().map(|c| (c.key.clone(), c.name.clone(), c.track_count, c.album_count, c.lead_id.clone())).collect();
            assert_eq!(got, want, "{sname}/{fname}");
        }
    }

    // Play queues each listed artist's tracks in library order, artist by artist.
    let order = filter_sorted(&groups, &sort_artists(&groups, ArtistSort::ByTracks, &ratings), tracks, &liked, true, "");
    let want = visible_track_ids(&groups, &order, tracks);
    let cards = sql_cards(&lib, &ArtistQuery { fav_only: true, filter: String::new(), sort: ArtistSort::ByTracks, ..Default::default() });
    let got: Vec<String> = cards.iter().flat_map(|c| query_ids(&lib, &artist_tracks_query(&c.key))).collect();
    assert_eq!(got, want);
}

/// Each artist's page: its tracks, albums (editions with their covered lead), length, genres and liked state.
#[test]
fn artist_pages_match_old_detail_pages() {
    let (lib, liked, _) = oracle_library("artists-page");
    let tracks = &lib.tracks;
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    for g in artist_index_groups(tracks) {
        let page = build_detail_page(tracks, &g.tracks, |id| liked_set.contains(id));
        let d = lib.store.artist_detail(&g.key).unwrap().unwrap_or_else(|| panic!("no page for {}", g.key));
        assert_eq!((d.name.as_str(), d.track_count, d.album_count), (g.name.as_str(), g.tracks.len() as u64, g.album_count as u64), "{}", g.key);
        assert_eq!((&*d.ids, d.any_liked, d.lead.id.as_str()), (&*page.ids, page.any_liked, tracks[g.lead].id.as_str()), "{}", g.key);
        assert!((d.total_secs - page.total_secs).abs() < 1e-6, "{}", g.key);
        assert_eq!(d.genres, g.genres, "{}", g.key);
        let albums: Vec<(&str, &[String], &str)> = d.albums.iter().map(|a| (a.key.as_str(), &*a.ids, a.lead.id.as_str())).collect();
        let want: Vec<(&str, &[String], &str)> = page.albums.iter().map(|a| (a.key.as_str(), &*a.ids, tracks[a.lead].id.as_str())).collect();
        assert_eq!(albums, want, "{}", g.key);
    }
    assert!(lib.store.artist_detail("nobody here").unwrap().is_none());
}
