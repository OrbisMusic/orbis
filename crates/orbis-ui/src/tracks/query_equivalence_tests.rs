#![allow(clippy::unwrap_used)]

//! The catalog's SQL answers must equal the in-memory tracks view for the same question (Phase 2 of the
//! million-track plan): pages move to the SQL path in Phase 4 without anything changing on screen.

use super::state::{TrackSortColumn, TracksViewState};
use crate::rating::Ratings;
use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::library_query::Listing;
use orbis_types::{PersistedSession, StoreWrite, Track};
use std::path::PathBuf;

const TITLES: [&str; 9] = ["Ngủ ngon", "Hương Sen", "So What", "so what", "Đồi Cỏ Non", "Blue in Green", "ab", "Zed", "Ångström"];
const ARTISTS: [&str; 7] = ["Miles Davis", "miles davis", "Đạt", "", "Unknown Artist", "Zeta", "Bond"];
const ALBUMS: [&str; 6] = ["Kind of Blue", "Local Library", "Nhạc Trẻ 2", "Kind of Blue (Remaster)", "Zed", "A"];
const GENRES: [&str; 6] = ["Jazz", "Lossless", "rock", "Nhạc Trẻ", "", "Classical"];
const FORMATS: [(&str, u32, u8, bool, bool); 5] = [
    ("FLAC", 44_100, 16, false, false),
    ("flac", 96_000, 24, false, false),
    ("MP3", 44_100, 16, true, false),
    ("DSF", 2_822_400, 1, false, true),
    ("WAV", 48_000, 24, false, false),
];

pub(crate) fn fixture(n: usize) -> Vec<Track> {
    (0..n)
        .map(|i| {
            let (format, sample_rate, bit_depth, is_lossy, is_dsd) = FORMATS[i * 7 % 5];
            Track {
                id: if i % 3 == 0 { format!("seed-{i}") } else { format!("local-{i}") },
                title: TITLES[i * 5 % 9].into(),
                album: ALBUMS[i * 5 % 6].into(),
                artist: ARTISTS[i % 7].into(),
                genre: GENRES[i * 11 % 6].into(),
                duration: (i % 13) as f64 * 10.0,
                sample_rate,
                bit_depth,
                format: format.into(),
                is_lossy,
                is_dsd,
                wave: Vec::new(),
                cover_path: (i % 4 == 0).then(|| PathBuf::from(format!("/covers/{i}.jpg"))),
                audio_path: PathBuf::from(format!("/music/{i}.flac")),
            }
        })
        .collect()
}

pub(crate) struct Library {
    pub store: OrbisStore,
    pub tracks: Vec<Track>,
    pub session: PersistedSession,
    dir: PathBuf,
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `fixture(n)` with likes, ratings and play counts, as `library_of` saves it.
pub(crate) fn library(tag: &str, n: usize) -> Library {
    let tracks = fixture(n);
    let mut session = PersistedSession { liked: tracks.iter().step_by(7).map(|t| t.id.clone()).collect(), ..Default::default() };
    session.liked.push("gone-offline".into());
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            session.ratings.insert(format!("t:{}", t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            session.play_counts.insert(t.id.clone(), (i % 4) as u32);
        }
    }
    library_of(tag, tracks, session)
}

/// Tracks saved, mirrored in display order, and user state saved — the same state the UI would hold.
pub(crate) fn library_of(tag: &str, tracks: Vec<Track>, session: PersistedSession) -> Library {
    let dir = std::env::temp_dir().join(format!("orbis-ui-query-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).unwrap();
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks.clone())).unwrap();
    db.store(StoreWrite::Session(Box::new(session.clone()))).unwrap();
    Library { store, tracks, session, dir }
}

fn ui_ids(lib: &Library, view: &TracksViewState) -> Vec<String> {
    let ratings: &Ratings = &lib.session.ratings;
    view.visible_indices(&lib.tracks, &lib.session.liked, ratings, &lib.session.play_counts).iter().map(|&i| lib.tracks[i].id.clone()).collect()
}

fn sql_ids(lib: &Library, view: &TracksViewState) -> Vec<String> {
    query_ids(lib, &view.to_query())
}

/// Every page of the listing, joined: what the page source shows, row by row.
pub(crate) fn query_ids(lib: &Library, q: &orbis_types::library_query::LibraryQuery) -> Vec<String> {
    let id = lib.store.open_listing(&Listing::Tracks(q.clone())).unwrap().id;
    (0..).map(|p| lib.store.track_page(id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect()
}

fn query_count(lib: &Library, view: &TracksViewState) -> u64 {
    lib.store.open_listing(&Listing::Tracks(view.to_query())).unwrap().total
}

#[test]
fn query_matches_visible_indices() {
    let lib = library("equiv", 300);
    let sorts = [
        TrackSortColumn::Index,
        TrackSortColumn::Title,
        TrackSortColumn::Duration,
        TrackSortColumn::Artist,
        TrackSortColumn::Album,
        TrackSortColumn::Format,
        TrackSortColumn::Genre,
        TrackSortColumn::Rating,
        TrackSortColumn::Plays,
    ];
    let filters: Vec<(&str, TracksViewState)> = vec![
        ("none", TracksViewState::default()),
        ("liked", TracksViewState { favorites_only: true, ..Default::default() }),
        ("liked table", TracksViewState::liked_table()),
        ("artist", TracksViewState { only_artist: Some("miles davis".into()), ..Default::default() }),
        ("album", TracksViewState { only_album: Some(lib.tracks[1].cluster_key()), ..Default::default() }),
        ("local", TracksViewState { local_only: true, ..Default::default() }),
        ("lossless", TracksViewState { focus_format: Some("lossless".into()), ..Default::default() }),
        ("hires", TracksViewState { focus_format: Some("hires".into()), ..Default::default() }),
        ("FLAC", TracksViewState { focus_format: Some("FLAC".into()), ..Default::default() }),
        ("genre", TracksViewState { focus_genre: Some("jazz".into()), ..Default::default() }),
        ("rating", TracksViewState { min_rating: 3, ..Default::default() }),
        ("title", TracksViewState { title_query: "ng".into(), ..Default::default() }),
        ("artist q", TracksViewState { artist_query: "Đ".into(), ..Default::default() }),
        ("album q", TracksViewState { album_query: " blue ".into(), ..Default::default() }),
    ];
    for (name, base) in &filters {
        for sort in sorts {
            for asc in [true, false] {
                let view = TracksViewState { sort_col: sort, sort_asc: asc, ..base.clone() };
                let ui = ui_ids(&lib, &view);
                assert!(!ui.is_empty() && (ui.len() < 300 || *name == "none"), "{name}: the filter must select a real subset");
                assert_eq!(sql_ids(&lib, &view), ui, "{name} / {sort:?} / asc={asc}");
                assert_eq!(query_count(&lib, &view), ui.len() as u64, "{name} count");
            }
        }
    }
}

#[test]
fn rating_sort_keeps_unrated_last_both_ways() {
    let lib = library("rating", 60);
    for asc in [true, false] {
        let view = TracksViewState { sort_col: TrackSortColumn::Rating, sort_asc: asc, ..Default::default() };
        let ids = sql_ids(&lib, &view);
        let rated = |id: &String| lib.session.ratings.contains_key(&format!("t:{id}"));
        let first_unrated = ids.iter().position(|id| !rated(id)).unwrap();
        assert!(ids[first_unrated..].iter().all(|id| !rated(id)), "asc={asc}");
    }
}

#[test]
fn offline_liked_track_is_not_returned() {
    let lib = library("offline", 40);
    let view = TracksViewState { favorites_only: true, ..Default::default() };
    let ids = sql_ids(&lib, &view);
    assert!(!ids.iter().any(|id| id == "gone-offline"));
    assert_eq!(query_count(&lib, &view), ids.len() as u64);
}

#[test]
fn query_position_matches_index() {
    let lib = library("position", 80);
    let view = TracksViewState { sort_col: TrackSortColumn::Title, sort_asc: false, ..Default::default() };
    let q = view.to_query();
    let ids = query_ids(&lib, &q);
    for i in [0, 1, 17, 40, ids.len() - 1] {
        assert_eq!(lib.store.query_position(&q, &ids[i]).unwrap(), Some(i as u64));
    }
    assert_eq!(lib.store.query_position(&q, "nope").unwrap(), None);
}

#[test]
fn groups_match_ui_grouping() {
    use crate::library_logic::{GenreSort, album_index_groups, cmp_ci, genre_index_groups};
    use orbis_types::library_query::GroupKind;
    let lib = library("groups", 300);
    let t = &lib.tracks;
    let lead = |ix: &[usize]| ix.iter().copied().find(|&i| t[i].cover_path.is_some()).unwrap_or(ix[0]);
    // (key, name, tracks, albums, lead, first index), sorted like the SQL: name, then first appearance.
    let sorted = |mut v: Vec<(String, String, u64, u64, String, usize)>| {
        v.sort_by(|a, b| cmp_ci(&a.1, &b.1).then(a.5.cmp(&b.5)));
        v.into_iter().map(|(k, n, c, a, l, _)| (k, n, c, a, l)).collect::<Vec<_>>()
    };
    let sql = |kind| -> Vec<_> {
        let info = lib.store.open_listing(&Listing::Groups(kind)).unwrap();
        let rows: Vec<_> = (0..).map(|p| lib.store.group_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
        assert_eq!(info.total, rows.len() as u64);
        rows.into_iter().map(|g| (g.key, g.name, g.track_count, g.album_count, g.lead_id)).collect()
    };

    let artists = crate::artists::old_grid::artist_index_groups(t)
        .into_iter()
        .map(|g| (g.key, g.name, g.tracks.len() as u64, g.album_count as u64, t[lead(&g.tracks)].id.clone(), g.tracks[0]))
        .collect();
    assert_eq!(sql(GroupKind::Artist), sorted(artists));

    let genres = genre_index_groups(t, GenreSort::Alphabetical, false)
        .into_iter()
        .map(|g| {
            (orbis_types::catalog_keys::sort_key(&g.name), g.name, g.tracks.len() as u64, g.album_count as u64, t[lead(&g.tracks)].id.clone(), g.tracks[0])
        })
        .collect();
    assert_eq!(sql(GroupKind::Genre), sorted(genres));

    let albums = album_index_groups(t).into_iter().map(|(k, ix)| (k, t[ix[0]].album.clone(), ix.len() as u64, 1, t[lead(&ix)].id.clone(), ix[0])).collect();
    assert_eq!(sql(GroupKind::Album), sorted(albums));
}

/// The oracle digest of a list: the first 16 hex of the blake3 of its lines.
pub(crate) fn digest_strs<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let mut h = blake3::Hasher::new();
    for s in items {
        h.update(s.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

pub(crate) fn digest_ids(ids: &[String]) -> String {
    digest_strs(ids.iter().map(String::as_str))
}
