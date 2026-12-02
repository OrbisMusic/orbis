use super::*;
use std::path::PathBuf;

fn mk_track(id: &str, title: &str, album: &str, artist: &str, genre: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![100; 8],
        cover_path: None,
        audio_path: PathBuf::from("demo.flac"),
    }
}

#[test]
fn groups_multi_track_albums_and_matches_genre_queries() {
    let tracks = vec![
        mk_track("1", "So What", "Kind of Blue (Remaster)", "Miles Davis", "Jazz"),
        mk_track("2", "Freddie Freeloader", "Kind of Blue", "Miles Davis", "Jazz"),
        mk_track("3", "Midnight", "Nocturne", "Nils Frahm", "Ambient"),
    ];
    let albums = group_albums(&tracks);
    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].tracks.len(), 2);
    assert_eq!(tracks_in_album(&tracks, "2").len(), 2);
    assert!(track_matches_query(&tracks[0], "jazz"));
    assert!(!track_matches_query(&tracks[2], "jazz"));

    let by_alb = group_genres(&tracks, GenreSort::ByAlbums, false);
    assert_eq!(by_alb.len(), 2);
    assert_eq!(by_alb[0].name, "Jazz");
    assert_eq!(by_alb[0].album_count, 1);
    assert_eq!(by_alb[0].tracks.len(), 2);
    let alpha = group_genres(&tracks, GenreSort::Alphabetical, false);
    assert_eq!(alpha[0].name, "Ambient");

    let all_by_alb = group_genres(&tracks, GenreSort::ByAlbums, true);
    assert_eq!(all_by_alb.len(), 27);
    assert_eq!(all_by_alb[0].name, "Jazz");
    assert_eq!(all_by_alb[1].name, "Ambient");
    assert_eq!(all_by_alb[2].tracks.len(), 0);
    let all_alpha = group_genres(&tracks, GenreSort::Alphabetical, true);
    assert_eq!(all_alpha[0].name, "Ambient");
    assert_eq!(all_alpha[1].name, "Avant-Garde");
}

#[test]
fn shuffle_keeps_anchor_first_and_permutes_remaining_tracks() {
    let base: Vec<String> = (0..10).map(|i| format!("t-{i}")).collect();
    let shuffled = build_shuffled_queue(&base, 3, 0xDEAD_BEEF_1234_5678);
    assert_eq!(shuffled.len(), base.len());
    assert_eq!(shuffled[0], "t-3");
    let mut sorted = shuffled.clone();
    sorted.sort();
    let mut expected = base.clone();
    expected.sort();
    assert_eq!(sorted, expected);
    let mut reversed_rest: Vec<String> = base.iter().filter(|id| *id != "t-3").cloned().collect();
    reversed_rest.reverse();
    assert_ne!(&shuffled[1..], reversed_rest.as_slice());
}

#[test]
fn untagged_files_stay_singles_instead_of_one_local_library_album() {
    let tracks = vec![
        mk_track("a", "Astronomia", "Local Library", "Unknown Artist", "Electronic"),
        mk_track("b", "Tonight", "local library ", "Unknown Artist", "Electronic"),
        mk_track("c", "Untitled", "", "Unknown Artist", ""),
        mk_track("d", "So What", "Kind of Blue", "Miles Davis", "Jazz"),
    ];
    assert!(!tracks[0].has_album() && !tracks[2].has_album() && tracks[3].has_album());
    assert_ne!(tracks[0].cluster_key(), tracks[1].cluster_key());
    assert_eq!(tracks_in_album(&tracks, "a").len(), 1, "a single's album view is just itself");
    let albums = group_albums(&tracks);
    assert_eq!(albums.len(), 1, "only the tagged album is listed");
    assert_eq!(albums[0].lead.id, "d");
}

#[test]
fn every_track_of_an_album_shares_the_album_cards_cover_seed() {
    let tracks = vec![
        mk_track("a1", "One", "Blue Hour", "Vela North", "Ambient"),
        mk_track("a2", "Two", "Blue Hour", "Vela North", "Ambient"),
        mk_track("s1", "Single", "Local Library", "Someone", "Pop"),
    ];
    let albums = group_albums(&tracks);
    assert_eq!(albums.len(), 1);
    for t in &albums[0].tracks {
        assert_eq!(crate::cover::track_cover_seed(t), albums[0].key, "card and track rows pick the same pattern");
    }
    assert_eq!(crate::cover::track_cover_seed(&tracks[2]), "s1", "an untagged single keeps its own pattern");
}

#[test]
fn contains_ci_matches_like_lowercase_contains() {
    for (hay, needle) in [
        ("Kind of Blue", "blue"),
        ("Kind of Blue", "kind of"),
        ("Kind of Blue", "red"),
        ("ab", "abc"),
        ("x", ""),
        ("Hương Sen", "hương"),
        ("HƯƠNG SEN", "ương s"),
        ("Đồi Cỏ Non", "đồi cỏ"),
        ("Đồi", "doi"),
        ("Ab", ""),
    ] {
        assert_eq!(contains_ci(hay, needle), hay.to_lowercase().contains(needle), "{hay:?} / {needle:?}");
    }
}

#[test]
fn keyed_cache_rebuilds_only_when_the_key_changes() {
    let cache = KeyedCache::<Vec<GenreIndexGroup>>::default();
    let tracks = vec![mk_track("1", "So What", "Kind of Blue", "Miles Davis", "Jazz"), mk_track("2", "Midnight", "Nocturne", "Nils Frahm", "Ambient")];
    let build = || genre_index_groups(&tracks, GenreSort::ByAlbums, false);
    let first = cache.get((1_u64, GenreSort::ByAlbums), build);
    assert!(Rc::ptr_eq(&first, &cache.get((1_u64, GenreSort::ByAlbums), || unreachable!("same key serves the cache"))));
    assert!(!Rc::ptr_eq(&first, &cache.get((2_u64, GenreSort::ByAlbums), build)), "a new catalog rev rebuilds");
    // The cached index form resolves to the same groups as the borrowed one.
    let resolved: Vec<_> = first.iter().map(|g| g.resolve(&tracks)).map(|g| (g.name, g.tracks.len(), g.lead.map(|t| t.id.clone()))).collect();
    let direct: Vec<_> =
        group_genres(&tracks, GenreSort::ByAlbums, false).into_iter().map(|g| (g.name, g.tracks.len(), g.lead.map(|t| t.id.clone()))).collect();
    assert_eq!(resolved, direct);
}

#[test]
fn catalog_sort_key_orders_like_cmp_ci() {
    use orbis_types::catalog_keys::sort_key;
    let names = ["Đặng Thùy", "dang thuy", "Ánh", "anh", "Zeta", "Ωmega", "ωmega", "Άλφα", "alpha", "Bùi", "", "Ếch"];
    for a in names {
        for b in names {
            assert_eq!(sort_key(a).cmp(&sort_key(b)), cmp_ci(a, b), "{a:?} vs {b:?}");
        }
    }
}
