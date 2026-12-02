#![allow(clippy::unwrap_used)]

//! The playlist table's rows (and their slots) read from the catalog equal what the in-memory sort listed
//! (`TracksViewState::sort_slots`, still used by the mix pages) for the same playlist and table state.

use super::state::playlist_query;
use crate::tracks::query_equivalence_tests::{Library, fixture, library_of};
use crate::tracks::{TrackSortColumn, TracksViewState};
use orbis_types::library_query::Listing;
use orbis_types::{PersistedSession, Playlist, Track};
use std::collections::HashMap;

const KEY: &str = "pl-1";

fn inputs() -> (Vec<Track>, Vec<String>, PersistedSession) {
    let tracks = fixture(2_000);
    let mut songs: Vec<String> = tracks.iter().step_by(6).map(|t| t.id.clone()).collect();
    songs.insert(3, "gone-offline".into());
    songs.push(tracks[0].id.clone());
    songs.push(tracks[6].id.clone());
    songs.push("missing-end".into());
    let mut session = PersistedSession { playlists: vec![Playlist { key: KEY.into(), name: "P".into(), songs: songs.clone(), smart: None }], ..Default::default() };
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            session.ratings.insert(format!("t:{}", t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            session.play_counts.insert(t.id.clone(), ((i * 3) % 19 + 1) as u32);
        }
    }
    (tracks, songs, session)
}

/// Every page of the listing as `slot:id`, like the page source reads them.
fn slots(lib: &Library, table: &TracksViewState) -> Vec<String> {
    let info = lib.store.open_listing(&Listing::Tracks(playlist_query(table, KEY))).unwrap();
    (0..)
        .map(|p| lib.store.slot_page(info.id, p).unwrap())
        .take_while(|page| !page.is_empty())
        .flatten()
        .map(|(slot, id)| format!("{slot}:{id}"))
        .collect()
}

#[test]
fn playlist_rows_match_old_selection() {
    let (tracks, songs, session) = inputs();
    let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    let (ratings, plays) = (session.ratings.clone(), session.play_counts.clone());
    let lib = library_of("playlist-rows", tracks.clone(), session);
    for (name, col, asc, tq, aq, alq) in [
        ("idx_asc", TrackSortColumn::Index, true, "", "", ""),
        ("idx_desc", TrackSortColumn::Index, false, "", "", ""),
        ("title_asc", TrackSortColumn::Title, true, "", "", ""),
        ("artist_asc", TrackSortColumn::Artist, true, "", "", ""),
        ("rating_asc", TrackSortColumn::Rating, true, "", "", ""),
        ("rating_desc", TrackSortColumn::Rating, false, "", "", ""),
        ("plays_asc", TrackSortColumn::Plays, true, "", "", ""),
        ("plays_desc", TrackSortColumn::Plays, false, "", "", ""),
        ("filter_ng", TrackSortColumn::Index, true, "ng", "", ""),
        ("filter_dat", TrackSortColumn::Index, true, "", "đạt", ""),
        ("filter_blue", TrackSortColumn::Index, true, "", "", "blue"),
    ] {
        let mut table = TracksViewState::playlist_page();
        table.sort_col = col;
        table.sort_asc = asc;
        table.title_query = tq.into();
        table.artist_query = aq.into();
        table.album_query = alq.into();
        let rows = songs.iter().enumerate().filter_map(|(slot, id)| by_id.get(id.as_str()).map(|&t| (slot, t))).collect();
        let old: Vec<String> = table.sort_slots(rows, &ratings, &plays).into_iter().map(|(slot, t)| format!("{slot}:{}", t.id)).collect();
        assert_eq!(slots(&lib, &table), old, "{name}");
    }
}
