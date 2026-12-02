use super::*;
use std::path::PathBuf;

fn mk(id: &str, album: &str, artist: &str, rate: u32, lossy: bool) -> Track {
    Track {
        id: id.into(),
        title: format!("T-{id}"),
        album: album.into(),
        artist: artist.into(),
        genre: "Jazz".into(),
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
fn filters_by_favorite_and_query_and_sorts_deterministically() {
    let tracks = vec![mk("1", "Solaris", "Zeta", 44_100, true), mk("2", "Blue Hour", "Alpha", 96_000, false), mk("3", "Blue Hour", "Alpha", 96_000, false)];
    let by_artist = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByArtist, &Ratings::new(), &AlbumDates::new());
    assert_eq!(by_artist.len(), 2);
    assert_eq!(by_artist[0].lead.artist, "Alpha");
    let by_fmt = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByFormat, &Ratings::new(), &AlbumDates::new());
    assert_eq!(by_fmt[0].lead.album, "Blue Hour");
    let fav = filter_and_sort_albums(&tracks, &["1".into()], true, "", AlbumSort::ByTitle, &Ratings::new(), &AlbumDates::new());
    assert_eq!(fav.len(), 1);
    assert_eq!(fav[0].lead.album, "Solaris");
    let q = filter_and_sort_albums(&tracks, &[], false, "alpha", AlbumSort::ByTracks, &Ratings::new(), &AlbumDates::new());
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].tracks.len(), 2);
}

#[test]
fn sorts_by_date_added_and_release_year_newest_first() {
    let tracks = vec![mk("1", "Old", "A", 44_100, false), mk("2", "New", "B", 44_100, false), mk("3", "Fresh", "C", 44_100, false)];
    let dates: AlbumDates = [("1".into(), (1, Some(1959), 0)), ("2".into(), (2, None, 0))].into();
    let added = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByAdded, &Ratings::new(), &dates);
    assert_eq!(added.iter().map(|g| g.lead.album.as_str()).collect::<Vec<_>>(), ["Fresh", "New", "Old"]);
    let rel = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByRelease, &Ratings::new(), &dates);
    assert_eq!(rel[0].lead.album, "Old");
}

#[test]
fn sorts_albums_by_explicit_rating_with_unrated_last() {
    let tracks = vec![mk("1", "Solaris", "Zeta", 44_100, true), mk("2", "Blue Hour", "Alpha", 96_000, false), mk("3", "Comet", "Beta", 96_000, false)];
    let key = |album: &str| album_key(&group_albums(&tracks).into_iter().find(|g| g.lead.album == album).unwrap().key);
    let ratings: Ratings = [(key("Solaris"), 2), (key("Comet"), 4)].into_iter().collect();
    let sorted = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByRating, &ratings, &Default::default());
    assert_eq!(sorted.iter().map(|g| g.lead.album.as_str()).collect::<Vec<_>>(), ["Comet", "Solaris", "Blue Hour"]);
    assert_eq!(AlbumSort::ByFormat.next(), AlbumSort::ByRating);
}

#[test]
fn album_cache_reuses_views_until_an_input_changes() {
    let tracks = vec![mk("1", "Solaris", "Zeta", 44_100, true), mk("2", "Blue Hour", "Alpha", 96_000, false), mk("3", "Blue Hour", "Alpha", 96_000, false)];
    let cache = AlbumCache::default();
    let (r, d) = (Ratings::new(), AlbumDates::new());
    let mut q = AlbumViewQuery { liked: &[], liked_rev: 0, fav_only: false, query: "", sort: AlbumSort::ByTitle, stats_rev: 0 };
    let v = cache.view("albums", &tracks, 1, &q, &r, &d);
    assert_eq!(v.cards.iter().map(|c| c.album.as_str()).collect::<Vec<_>>(), ["Blue Hour", "Solaris"]);
    assert_eq!(v.track_ids.as_slice(), ["2", "3", "1"]);
    assert!(Rc::ptr_eq(&v, &cache.view("albums", &tracks, 1, &q, &r, &d)));
    assert_eq!(cache.groups(&tracks, 1).len(), 2);
    q.sort = AlbumSort::ByArtist;
    assert!(!Rc::ptr_eq(&v, &cache.view("albums", &tracks, 1, &q, &r, &d)));
    assert_eq!(cache.view("albums", &tracks, 2, &q, &r, &d).cards[0].artist, "Alpha", "new tracks_rev rebuilds");
}
