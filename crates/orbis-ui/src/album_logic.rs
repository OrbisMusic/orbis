use crate::library_logic::{AlbumGroup, cmp_ci, group_albums};
use crate::rating::{Ratings, album_key, rating_in, sort_by_rating};
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

pub use orbis_types::library_query::AlbumSort;

/// Per track id of a bounded set (the mixes' candidates): (catalog row, release year, unix seconds added or 0).
pub type AlbumDates = HashMap<String, (i64, Option<u16>, u64)>;

pub fn filter_and_sort_albums<'a>(
    tracks: &'a [Track],
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
    ratings: &Ratings,
    dates: &AlbumDates,
) -> Vec<AlbumGroup<'a>> {
    filter_and_sort_grouped(group_albums(tracks), liked, fav_only, query, sort, ratings, dates)
}

pub fn filter_and_sort_grouped<'a>(
    grouped: Vec<AlbumGroup<'a>>,
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
    ratings: &Ratings,
    dates: &AlbumDates,
) -> Vec<AlbumGroup<'a>> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only { liked.iter().map(String::as_str).collect() } else { HashSet::new() };
    let mut albums: Vec<AlbumGroup<'a>> = grouped
        .into_iter()
        .map(|mut grp| {
            if grp.lead.cover_path.is_none()
                && let Some(&with_art) = grp.tracks.iter().find(|t| t.cover_path.is_some())
            {
                grp.lead = with_art;
            }
            grp
        })
        .filter(|grp| !fav_only || grp.tracks.iter().any(|t| liked_set.contains(t.id.as_str())))
        .filter(|grp| {
            q.is_empty()
                || crate::library_logic::contains_ci(&grp.lead.album, &q)
                || crate::library_logic::contains_ci(&grp.lead.artist, &q)
                || crate::library_logic::contains_ci(&grp.lead.genre, &q)
                || crate::library_logic::contains_ci(&grp.lead.format, &q)
        })
        .collect();

    match sort {
        // Newest first. Tracks the DB hasn't seen yet were just scanned, so they count as newest.
        AlbumSort::ByAdded => {
            albums.sort_by_cached_key(|g| std::cmp::Reverse(g.tracks.iter().map(|t| dates.get(&t.id).map_or(i64::MAX, |d| d.0)).min().unwrap_or(i64::MAX)))
        }
        // Newest release first; albums without a year tag go last.
        AlbumSort::ByRelease => {
            albums.sort_by(|a, b| cmp_ci(&a.lead.album, &b.lead.album));
            albums.sort_by_cached_key(|g| std::cmp::Reverse(g.tracks.iter().filter_map(|t| dates.get(&t.id)?.1).max()));
        }
        AlbumSort::ByArtist => albums.sort_by(|a, b| cmp_ci(&a.lead.artist, &b.lead.artist).then_with(|| cmp_ci(&a.lead.album, &b.lead.album))),
        AlbumSort::ByRating => {
            albums.sort_by(|a, b| cmp_ci(&a.lead.album, &b.lead.album));
            sort_by_rating(&mut albums, |g| rating_in(ratings, &album_key(&g.key)));
        }
        AlbumSort::ByTitle => albums.sort_by(|a, b| cmp_ci(&a.lead.album, &b.lead.album).then_with(|| cmp_ci(&a.lead.artist, &b.lead.artist))),
        AlbumSort::ByTracks => albums.sort_by(|a, b| b.tracks.len().cmp(&a.tracks.len()).then_with(|| cmp_ci(&a.lead.album, &b.lead.album))),
        AlbumSort::ByFormat => albums.sort_by(|a, b| {
            a.lead
                .is_lossy
                .cmp(&b.lead.is_lossy)
                .then_with(|| b.lead.sample_rate.cmp(&a.lead.sample_rate))
                .then_with(|| b.lead.bit_depth.cmp(&a.lead.bit_depth))
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
    }
    albums
}

#[cfg(test)]
mod tests;
