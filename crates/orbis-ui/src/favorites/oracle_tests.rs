#![allow(clippy::unwrap_used)]

//! The liked tracks table and the liked albums read from the catalog equal what the in-memory selection listed.

use super::state::{FavoritesViewState, liked_all};
use crate::tracks::TrackSortColumn;
use crate::tracks::query_equivalence_tests::{Library, fixture, library_of, query_ids};
use orbis_types::library_query::{GroupRow, Listing};
use orbis_types::{PersistedSession, Track};
use std::collections::HashMap;

fn inputs() -> (Vec<Track>, PersistedSession) {
    let tracks = fixture(2_000);
    let mut session = PersistedSession { liked: tracks.iter().step_by(7).map(|t| t.id.clone()).collect(), ..Default::default() };
    session.liked.insert(5, "missing-track".into());
    session.liked.push("gone-offline".into());
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            session.ratings.insert(format!("t:{}", t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            session.play_counts.insert(t.id.clone(), ((i * 3) % 19 + 1) as u32);
        }
    }
    (tracks, session)
}

fn albums(lib: &Library, filter: &str) -> Vec<GroupRow> {
    let info = lib.store.open_listing(&Listing::LikedAlbums(filter.to_string())).unwrap();
    let rows: Vec<GroupRow> = (0..).map(|p| lib.store.group_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
    assert_eq!(rows.len() as u64, info.total, "{filter}");
    rows
}

#[test]
fn favorites_match_old_selection() {
    let (tracks, session) = inputs();
    let idx: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    let lib = library_of("favorites-rows", tracks.clone(), session.clone());

    // The liked albums: first seen newest-liked first, counting the liked tracks, led by the newest-liked one.
    for filter in ["", "miles", "nhạc", "blue"] {
        let liked: Vec<&Track> = session
            .liked
            .iter()
            .rev()
            .filter_map(|id| idx.get(id.as_str()).copied())
            .filter(|t| filter.is_empty() || crate::library_logic::track_matches_query(t, filter))
            .collect();
        let mut old: Vec<(String, usize, String)> = Vec::new();
        for t in liked {
            match old.iter_mut().find(|(k, _, _)| *k == t.cluster_key()) {
                Some(group) => group.1 += 1,
                None => old.push((t.cluster_key(), 1, t.id.clone())),
            }
        }
        let new: Vec<(String, usize, String)> = albums(&lib, filter).into_iter().map(|g| (g.key, g.track_count as usize, g.lead_id)).collect();
        assert_eq!(new, old, "albums:{filter}");
    }

    // The table, in every order the page offers.
    let base = FavoritesViewState::default().table;
    for (name, col, asc, tq, fmt) in [
        ("idx_asc", TrackSortColumn::Index, true, "", None),
        ("idx_desc", TrackSortColumn::Index, false, "", None),
        ("title_asc", TrackSortColumn::Title, true, "", None),
        ("rating_asc", TrackSortColumn::Rating, true, "", None),
        ("plays_asc", TrackSortColumn::Plays, true, "", None),
        ("so_flac", TrackSortColumn::Artist, true, "so", Some("FLAC")),
    ] {
        let mut table = base.clone();
        table.sort_col = col;
        table.sort_asc = asc;
        table.title_query = tq.into();
        table.focus_format = fmt.map(str::to_string);
        let old: Vec<String> =
            table.visible_indices(&tracks, 1, &session.liked, &session.ratings, &session.play_counts).iter().map(|&i| tracks[i].id.clone()).collect();
        assert_eq!(query_ids(&lib, &table.to_query()), old, "table:{name}");
    }
    let live = session.liked.iter().filter(|id| idx.contains_key(id.as_str())).count();
    assert_eq!(query_ids(&lib, &liked_all()).len(), live, "every liked track that is in the library");
}
