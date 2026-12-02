//! The Tracks table's rows as the in-memory library answered them: the oracle the catalog listings are tested against.

use super::filter_sort::{PlayCounts, cmp_rows, play_count, query_hit};
use super::state::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::rating::{Ratings, rating_in, track_key};
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

impl TracksViewState {
    /// The rows of `tracks` this table shows, as positions.
    pub fn visible_indices(&self, tracks: &[Track], liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Vec<usize> {
        RowQuery::of(self).rows(tracks, liked, ratings, plays)
    }

    pub fn filter_and_sort<'a>(&self, tracks: &'a [Track], liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Vec<(usize, &'a Track)> {
        self.visible_indices(tracks, liked, ratings, plays).into_iter().map(|i| (i, &tracks[i])).collect()
    }
}

/// What a table's row list depends on from its view state, owned so a worker thread can build it.
struct RowQuery {
    sort_col: TrackSortColumn,
    sort_asc: bool,
    only_liked: bool,
    liked_table: bool,
    only_artist: Option<String>,
    only_album: Option<String>,
    local_only: bool,
    focus_format: Option<String>,
    focus_genre: Option<String>,
    min_rating: u8,
    tq: String,
    aq: String,
    alq: String,
}

impl RowQuery {
    fn of(v: &TracksViewState) -> Self {
        Self {
            sort_col: v.sort_col,
            sort_asc: v.sort_asc,
            only_liked: v.favorites_only || v.liked_table,
            liked_table: v.liked_table,
            only_artist: v.only_artist.clone(),
            only_album: v.only_album.clone(),
            local_only: v.local_only,
            focus_format: v.focus_format.clone(),
            focus_genre: v.focus_genre.clone(),
            min_rating: v.min_rating,
            tq: v.title_query.trim().to_lowercase(),
            aq: v.artist_query.trim().to_lowercase(),
            alq: v.album_query.trim().to_lowercase(),
        }
    }

    /// Positions in `tracks` of the rows, filtered and sorted.
    fn rows(&self, tracks: &[Track], liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Vec<usize> {
        let uses_rating = self.sort_col == TrackSortColumn::Rating || self.min_rating > 0;
        let liked_set: HashSet<&str> = if self.only_liked { liked.iter().map(String::as_str).collect() } else { HashSet::new() };
        // `liked` is oldest-first; the liked table's `#` order is newest-liked first.
        let like_rank: HashMap<&str, usize> =
            if self.liked_table { liked.iter().rev().enumerate().map(|(i, id)| (id.as_str(), i)).collect() } else { HashMap::new() };
        let pre_ratings: Vec<u8> = if uses_rating { tracks.iter().map(|tr| rating_in(ratings, &track_key(&tr.id))).collect() } else { Vec::new() };
        let skip_non_local = self.local_only && tracks.iter().any(|t| t.id.starts_with("local-"));
        let mut indices: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter(|&(i, tr)| {
                if self.min_rating > 0 && pre_ratings[i] < self.min_rating {
                    return false;
                }
                if self.only_liked && !liked_set.contains(tr.id.as_str()) {
                    return false;
                }
                if self.only_artist.as_ref().is_some_and(|k| crate::artists::state::artist_key(&tr.artist) != *k) {
                    return false;
                }
                if self.only_album.as_ref().is_some_and(|k| tr.cluster_key() != *k) {
                    return false;
                }
                if skip_non_local && !tr.id.starts_with("local-") {
                    return false;
                }
                if let Some(fmt) = self.focus_format.as_deref() {
                    let ok = match fmt {
                        "lossless" => !tr.is_lossy,
                        "hires" => tr.sample_rate >= 88_200 || tr.bit_depth >= 24 || tr.is_dsd,
                        other => tr.format.eq_ignore_ascii_case(other),
                    };
                    if !ok {
                        return false;
                    }
                }
                if let Some(genre) = self.focus_genre.as_deref()
                    && !resolve_track_genre(tr).eq_ignore_ascii_case(genre)
                {
                    return false;
                }
                query_hit(tr, &self.tq, &self.aq, &self.alq)
            })
            .map(|(i, _)| i)
            .collect();

        let pre_genres: Vec<String> = if self.sort_col == TrackSortColumn::Genre { tracks.iter().map(resolve_track_genre).collect() } else { Vec::new() };
        indices.sort_by(|&ia, &ib| {
            let (a, b) = (&tracks[ia], &tracks[ib]);
            let index_ord = if self.liked_table { like_rank[a.id.as_str()].cmp(&like_rank[b.id.as_str()]) } else { ia.cmp(&ib) };
            let genre = |i: usize| pre_genres.get(i).map_or("", String::as_str);
            let rating = |i: usize| pre_ratings.get(i).copied().unwrap_or(0);
            cmp_rows(
                self.sort_col,
                self.sort_asc,
                (ia, a, genre(ia), rating(ia), play_count(plays, a)),
                (ib, b, genre(ib), rating(ib), play_count(plays, b)),
                index_ord,
            )
        });
        indices
    }
}
