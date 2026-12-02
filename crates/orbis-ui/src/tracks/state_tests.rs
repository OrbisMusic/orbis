use super::*;
use crate::i18n::t;
use crate::rating::{Ratings, track_key};
use orbis_types::LocaleId;
use std::path::PathBuf;

fn mk(id: &str, title: &str, artist: &str, album: &str, dur: f64, fmt: &str, lossy: bool) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: "Electronic".into(),
        duration: dur,
        sample_rate: if lossy { 44_100 } else { 96_000 },
        bit_depth: if lossy { 16 } else { 24 },
        format: fmt.into(),
        is_lossy: lossy,
        is_dsd: false,
        wave: vec![64; 8],
        cover_path: None,
        audio_path: PathBuf::from("demo.flac"),
    }
}

#[test]
fn filters_and_sorts_tracks_accurately() {
    let tracks = vec![
        mk("1", "Victory", "Bond Quartet", "Unknown Album", 215.0, "FLAC", false),
        mk("2", "Fire", "Elektronomia", "Fire Single", 190.0, "MP3", true),
        mk("3", "Violin Celebration", "Elephant Parade", "Opening", 210.0, "FLAC", false),
    ];
    let liked = vec!["1".into(), "3".into()];
    let none = Ratings::new();
    let mut st = TracksViewState::default();
    assert_eq!(st.filter_and_sort(&tracks, 0, &liked, &none, &Default::default()).iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["1", "2", "3"]);

    st.favorites_only = true;
    st.focus_format = Some("hires".into());
    st.toggle_sort(TrackSortColumn::Duration);
    assert_eq!(st.filter_and_sort(&tracks, 0, &liked, &none, &Default::default()).iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["3", "1"]);

    st.title_query = "vic".into();
    let narrowed = st.filter_and_sort(&tracks, 0, &liked, &none, &Default::default());
    assert_eq!(narrowed.len(), 1);
    assert_eq!(narrowed[0].1.id, "1");
}

#[test]
fn sorts_and_filters_by_rating_and_refreshes_after_rating_change() {
    let tracks: Vec<Track> = ["1", "2", "3", "4"].iter().map(|id| mk(id, id, "A", "B", 200.0, "FLAC", false)).collect();
    let mut ratings: Ratings = [(track_key("2"), 3), (track_key("3"), 5), (track_key("4"), 3)].into_iter().collect();
    let ids = |st: &TracksViewState, r: &Ratings| {
        st.visible_indices(&tracks, 0, &[], r, &Default::default()).iter().map(|&i| tracks[i].id.clone()).collect::<Vec<_>>()
    };
    let mut st = TracksViewState::default();
    st.toggle_sort(TrackSortColumn::Rating);
    assert_eq!(ids(&st, &ratings), ["3", "2", "4", "1"]);
    st.toggle_sort(TrackSortColumn::Rating);
    assert_eq!(ids(&st, &ratings), ["2", "4", "3", "1"], "ascending keeps unrated last");

    st.min_rating = 4;
    assert_eq!(ids(&st, &ratings), ["3"]);
    ratings.insert(track_key("1"), 4);
    assert_eq!(ids(&st, &ratings), ["1", "3"], "rating change must invalidate the cached list");
    st.min_rating = 0;
    st.toggle_sort(TrackSortColumn::Rating);
    assert_eq!(ids(&st, &ratings), ["3", "1", "2", "4"]);
}

#[test]
fn detail_navigation_preserves_return_nav_and_caches_album_siblings() {
    let tracks = vec![
        mk("1", "Track A", "Artist X", "Album One", 210.0, "FLAC", false),
        mk("2", "Track B", "Artist X", "Album One", 195.0, "FLAC", false),
        mk("3", "Track C", "Artist Y", "Album Two", 180.0, "MP3", true),
    ];
    let mut st = TracksViewState::default();
    st.open_detail(&ActiveNav::Albums, "1");
    assert_eq!(st.selected_track.as_deref(), Some("1"));
    assert_eq!(st.detail_return_nav, Some(ActiveNav::Albums));
    assert_eq!(st.detail_tab, TrackDetailTab::Tracks);

    st.detail_tab = TrackDetailTab::Credits;
    st.open_detail(&ActiveNav::Tracks, "2");
    assert_eq!(st.selected_track.as_deref(), Some("2"));
    assert_eq!(st.detail_return_nav, Some(ActiveNav::Albums));
    assert_eq!(st.detail_tab, TrackDetailTab::Tracks);

    let sibs = st.sibling_indices(&tracks, 0, "2");
    assert_eq!(*sibs, vec![0, 1]);
    assert_eq!(*st.sibling_indices(&tracks, 0, "3"), vec![2]);

    assert_eq!(st.close_detail(), Some(ActiveNav::Albums));
    assert!(st.selected_track.is_none());
    assert!(st.detail_return_nav.is_none());

    st.open_detail(&ActiveNav::Tracks, "1");
    assert_eq!(st.close_detail(), None);
}

#[test]
fn all_tracks_locale_keys_resolve_across_locales() {
    let keys = [
        "tracks.title",
        "tracks.filtered_count",
        "tracks.focus",
        "tracks.focus_lossless",
        "tracks.focus_hires",
        "tracks.clear_filters",
        "tracks.col_track",
        "tracks.col_length",
        "tracks.col_artist",
        "tracks.col_album",
        "tracks.col_format",
        "tracks.col_genre",
        "tracks.filter_placeholder",
        "tracks.shuffle_all",
        "tracks.add_all_queue",
        "tracks.orbit_radio",
        "tracks.reset_columns",
        "tracks.queued_all",
        "tracks.empty_library",
        "tracks.empty_filtered",
        "tracks.col_rating",
        "tracks.rating_any",
    ];
    for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
        for key in keys {
            assert_ne!(t(loc, key), key, "missing locale key {key} for {loc:?}");
        }
    }
}

#[test]
fn liked_table_keeps_only_liked_newest_first_and_survives_clear_filters() {
    let tracks: Vec<Track> = ["1", "2", "3"].iter().map(|id| mk(id, id, "A", "B", 200.0, "FLAC", false)).collect();
    let liked: Vec<String> = vec!["3".into(), "1".into()]; // "1" liked last
    let none = Ratings::new();
    let ids = |st: &TracksViewState| st.filter_and_sort(&tracks, 0, &liked, &none, &Default::default()).iter().map(|(_, t)| t.id.clone()).collect::<Vec<_>>();
    let mut st = TracksViewState::liked_table();
    assert_eq!(ids(&st), ["1", "3"]);
    st.toggle_sort(TrackSortColumn::Index);
    assert_eq!(ids(&st), ["3", "1"]);
    st.clear_filters();
    assert_eq!(ids(&st), ["3", "1"], "clearing column filters never shows unliked tracks");
}

#[test]
fn page_tables_scope_to_album_artist_and_local_tracks() {
    let tracks = vec![
        mk("local-1", "A", "Bond", "Born", 200.0, "FLAC", false),
        mk("local-2", "B", "Bond", "Shine", 200.0, "FLAC", false),
        mk("demo-3", "C", "Bond", "Born", 200.0, "FLAC", false),
    ];
    let ids =
        |st: &TracksViewState| st.filter_and_sort(&tracks, 0, &[], &Ratings::new(), &Default::default()).iter().map(|(_, t)| t.id.clone()).collect::<Vec<_>>();
    let mut st = TracksViewState::album_page();
    st.only_album = Some(tracks[0].cluster_key());
    assert_eq!(ids(&st), ["local-1", "demo-3"]);
    // Switching album must not serve the cached list of the previous one.
    st.only_album = Some(tracks[1].cluster_key());
    assert_eq!(ids(&st), ["local-2"]);

    let mut st = TracksViewState::default();
    st.only_artist = Some(crate::artists::state::artist_key("Bond"));
    assert_eq!(ids(&st).len(), 3);
    st.only_artist = Some(crate::artists::state::artist_key("Nobody"));
    assert!(ids(&st).is_empty());

    let st = TracksViewState::genre_page();
    assert_eq!(ids(&st), ["local-1", "local-2"]);
}

#[test]
fn in_place_retag_refreshes_cached_page_list_once_rev_bumps() {
    let mut tracks = vec![mk("1", "A", "X", "B", 200.0, "FLAC", false), mk("2", "B", "X", "B", 200.0, "FLAC", false)];
    let mut st = TracksViewState::genre_page();
    st.focus_genre = Some("Electronic".into());
    assert_eq!(st.visible_indices(&tracks, 0, &[], &Ratings::new(), &Default::default()).len(), 2);
    tracks[0].genre = "Jazz".into();
    assert_eq!(st.visible_indices(&tracks, 0, &[], &Ratings::new(), &Default::default()).len(), 2, "same rev serves the cache");
    assert_eq!(*st.visible_indices(&tracks, 1, &[], &Ratings::new(), &Default::default()), vec![1], "bumped rev drops the retagged track");
}

#[test]
fn to_query_maps_every_filter() {
    use orbis_types::library_query::QuerySort;
    let st = TracksViewState {
        sort_col: TrackSortColumn::Plays,
        sort_asc: false,
        favorites_only: true,
        liked_table: true,
        only_artist: Some("miles davis".into()),
        only_album: Some("miles::kind".into()),
        local_only: true,
        focus_format: Some("hires".into()),
        focus_genre: Some("Jazz".into()),
        min_rating: 3,
        title_query: "  So What ".into(),
        artist_query: "  Miles ".into(),
        album_query: " KIND ".into(),
        ..Default::default()
    };
    let q = st.to_query();
    assert!(q.liked_only && q.liked_order && q.local_only);
    assert_eq!((q.artist_key.as_deref(), q.album_key.as_deref()), (Some("miles davis"), Some("miles::kind")));
    assert_eq!((q.focus_format.as_deref(), q.focus_genre.as_deref(), q.min_rating), (Some("hires"), Some("Jazz"), 3));
    assert_eq!((q.title_q.as_str(), q.artist_q.as_str(), q.album_q.as_str()), ("so what", "miles", "kind"));
    assert_eq!((q.sort, q.asc), (QuerySort::Plays, false));
    let fav_only = TracksViewState { favorites_only: true, ..Default::default() }.to_query();
    assert!(fav_only.liked_only && !fav_only.liked_order);
}
