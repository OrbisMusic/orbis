//! The catalog's SQL answers must equal the in-memory tracks view for the same question (Phase 2 of the
//! million-track plan): pages move to the SQL path in Phase 4 without anything changing on screen.

use super::state::{TrackSortColumn, TracksViewState};
use crate::rating::Ratings;
use orbis_db::{OrbisStore, PersistedSession};
use orbis_types::Track;
use std::path::PathBuf;

const TITLES: [&str; 9] = ["Ngủ ngon", "Hương Sen", "So What", "so what", "Đồi Cỏ Non", "Blue in Green", "ab", "Zed", "Ångström"];
const ARTISTS: [&str; 7] = ["Miles Davis", "miles davis", "Đạt", "", "Unknown Artist", "Zeta", "Bond"];
const ALBUMS: [&str; 6] = ["Kind of Blue", "Local Library", "Nhạc Trẻ 2", "Kind of Blue (Remaster)", "Zed", "A"];
const GENRES: [&str; 6] = ["Jazz", "Lossless", "rock", "Nhạc Trẻ", "", "Classical"];
const FORMATS: [(&str, u32, u8, bool, bool); 5] = [
    ("FLAC", 44_100, 16, false, false), ("flac", 96_000, 24, false, false), ("MP3", 44_100, 16, true, false),
    ("DSF", 2_822_400, 1, false, true), ("WAV", 48_000, 24, false, false),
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
                sample_rate, bit_depth, format: format.into(), is_lossy, is_dsd,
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
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); }
}

/// Tracks saved, mirrored in display order, and user state saved — the same state the UI would hold.
pub(crate) fn library(tag: &str, n: usize) -> Library {
    let dir = std::env::temp_dir().join(format!("orbis-ui-query-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
    let tracks = fixture(n);
    store.save_user_tracks(&tracks).unwrap();
    store.sync_display(&tracks).unwrap();
    let mut session = PersistedSession { liked: tracks.iter().step_by(7).map(|t| t.id.clone()).collect(), ..Default::default() };
    session.liked.push("gone-offline".into());
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 { session.ratings.insert(format!("t:{}", t.id), (i % 6) as u8); }
        if i % 4 != 0 { session.play_counts.insert(t.id.clone(), (i % 4) as u32); }
    }
    store.save_session(&session).unwrap();
    Library { store, tracks, session, dir }
}

fn ui_ids(lib: &Library, view: &TracksViewState) -> Vec<String> {
    let ratings: &Ratings = &lib.session.ratings;
    view.visible_indices(&lib.tracks, 1, &lib.session.liked, ratings, &lib.session.play_counts)
        .iter()
        .map(|&i| lib.tracks[i].id.clone())
        .collect()
}

fn sql_ids(lib: &Library, view: &TracksViewState) -> Vec<String> {
    lib.store.query_ids(&view.to_query(), 0, u64::MAX).unwrap()
}

#[test]
fn query_matches_visible_indices() {
    let lib = library("equiv", 300);
    let sorts = [
        TrackSortColumn::Index, TrackSortColumn::Title, TrackSortColumn::Duration, TrackSortColumn::Artist, TrackSortColumn::Album,
        TrackSortColumn::Format, TrackSortColumn::Genre, TrackSortColumn::Rating, TrackSortColumn::Plays,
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
                assert_eq!(lib.store.query_count(&view.to_query()).unwrap(), ui.len() as u64, "{name} count");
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
    assert_eq!(lib.store.query_count(&view.to_query()).unwrap(), ids.len() as u64);
}

#[test]
fn query_position_matches_index() {
    let lib = library("position", 80);
    let view = TracksViewState { sort_col: TrackSortColumn::Title, sort_asc: false, ..Default::default() };
    let q = view.to_query();
    let ids = lib.store.query_ids(&q, 0, u64::MAX).unwrap();
    for i in [0, 1, 17, 40, ids.len() - 1] {
        assert_eq!(lib.store.query_position(&q, &ids[i]).unwrap(), Some(i as u64));
    }
    assert_eq!(lib.store.query_position(&q, "nope").unwrap(), None);
    assert_eq!(lib.store.query_ids(&q, 10, 5).unwrap(), ids[10..15]);
}
