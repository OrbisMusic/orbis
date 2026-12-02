//! The Artists grid as it was computed in memory before the catalog answered for it: the reference the SQL listing
//! must reproduce. Test code only.

use super::state::{ArtistIndexGroup, ArtistSort};
use crate::library_logic::cmp_ci;
use crate::rating::{self, Ratings, rating_in, sort_by_rating};
use orbis_types::Track;
use std::collections::HashSet;

/// Every artist in display order.
pub(super) fn sort_artists(groups: &[ArtistIndexGroup], sort: ArtistSort, ratings: &Ratings) -> Vec<usize> {
    let mut order: Vec<usize> = (0..groups.len()).collect();
    let g = |i: &usize| &groups[*i];
    match sort {
        ArtistSort::ByName => order.sort_by(|a, b| cmp_ci(&g(a).name, &g(b).name)),
        ArtistSort::ByRating => {
            order.sort_by(|a, b| cmp_ci(&g(a).name, &g(b).name));
            sort_by_rating(&mut order, |i| rating_in(ratings, &rating::artist_key(&g(i).key)));
        }
        ArtistSort::ByAlbums => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.album_count.cmp(&a.album_count).then_with(|| b.tracks.len().cmp(&a.tracks.len())).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByTracks => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.tracks.len().cmp(&a.tracks.len()).then_with(|| b.album_count.cmp(&a.album_count)).then_with(|| cmp_ci(&a.name, &b.name))
        }),
        ArtistSort::ByFormat => order.sort_by(|a, b| {
            let (a, b) = (g(a), g(b));
            b.best_quality.cmp(&a.best_quality).then_with(|| cmp_ci(&a.name, &b.name))
        }),
    }
    order
}

/// Key, genres and album names, lowercased: what the filter matched, one line each.
fn search_text(g: &ArtistIndexGroup, tracks: &[Track]) -> String {
    let albums: HashSet<String> = g.tracks.iter().map(|&i| tracks[i].album.to_lowercase()).collect();
    let mut text = g.key.clone();
    for part in g.genres.iter().map(|g| g.to_lowercase()).chain(albums) {
        text.push('\n');
        text.push_str(&part);
    }
    text
}

/// The artists of `sorted` the filters keep, still in its order.
pub(super) fn filter_sorted(groups: &[ArtistIndexGroup], sorted: &[usize], tracks: &[Track], liked: &[String], fav_only: bool, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only { liked.iter().map(String::as_str).collect() } else { HashSet::new() };
    sorted
        .iter()
        .copied()
        .filter(|&g| !fav_only || groups[g].tracks.iter().any(|&i| liked_set.contains(tracks[i].id.as_str())))
        .filter(|&g| q.is_empty() || search_text(&groups[g], tracks).contains(&q))
        .collect()
}

/// Track ids of the artists in `order`, in that order (Play / Shuffle on the Artists page).
pub(super) fn visible_track_ids(groups: &[ArtistIndexGroup], order: &[usize], tracks: &[Track]) -> Vec<String> {
    order.iter().flat_map(|&g| groups[g].tracks.iter().map(|&i| tracks[i].id.clone())).collect()
}
