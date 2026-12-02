use super::state::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::{cmp_ci, contains_ci};
use crate::rating::{Ratings, cmp_rating, rating_in, track_key};
use orbis_types::Track;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Track id -> lifetime plays (`PersistedSession::play_counts`).
pub type PlayCounts = std::collections::BTreeMap<String, u32>;

/// Revisions standing in for the big inputs in a table's cache key, so a cache hit costs no pass over the
/// liked list, the ratings or a million play counts: bump one whenever its input changes.
#[derive(Debug, Clone, Copy, Hash)]
pub struct InputRevs {
    pub liked: (u64, usize),
    /// Ratings and play counts.
    pub stats: u64,
}

impl InputRevs {
    /// Revisions from the inputs' content (tests, and callers without revision counters).
    pub fn of(liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Self {
        let mut h = DefaultHasher::new();
        liked.hash(&mut h);
        let liked_h = h.finish();
        (ratings, plays).hash(&mut h);
        Self { liked: (liked_h, liked.len()), stats: h.finish() }
    }
}

impl TracksViewState {
    #[cfg(test)]
    pub fn visible_indices(&self, tracks: &[Track], rev: u64, liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Arc<Vec<usize>> {
        self.visible_indices_at(&Arc::new(tracks.to_vec()), rev, liked, ratings, plays, InputRevs::of(liked, ratings, plays))
    }

    pub fn visible_indices_at(
        &self,
        tracks: &Arc<Vec<Track>>,
        rev: u64,
        liked: &[String],
        ratings: &Ratings,
        plays: &PlayCounts,
        revs: InputRevs,
    ) -> Arc<Vec<usize>> {
        let uses_rating = self.sort_col == TrackSortColumn::Rating || self.min_rating > 0;
        let mut h = DefaultHasher::new();
        Self::tracks_fingerprint(tracks, rev).hash(&mut h);
        self.sort_col.hash(&mut h);
        self.sort_asc.hash(&mut h);
        let only_liked = self.favorites_only || self.liked_table;
        self.favorites_only.hash(&mut h);
        self.liked_table.hash(&mut h);
        self.only_artist.hash(&mut h);
        self.only_album.hash(&mut h);
        self.local_only.hash(&mut h);
        if only_liked {
            revs.liked.hash(&mut h);
        }
        self.focus_format.hash(&mut h);
        self.focus_genre.hash(&mut h);
        self.min_rating.hash(&mut h);
        if uses_rating || self.sort_col == TrackSortColumn::Plays {
            revs.stats.hash(&mut h);
        }
        self.title_query.hash(&mut h);
        self.artist_query.hash(&mut h);
        self.album_query.hash(&mut h);
        let key = h.finish().max(1);

        // Big libraries filter and sort on a worker; the rows shown so far stay up meanwhile (same catalog only).
        let valid = Self::tracks_fingerprint(tracks, rev);
        self.cache.borrow().rows.get(key, valid, tracks.len() < crate::bg_cache::BG_MIN_ITEMS, || {
            let q = RowQuery::of(self);
            let tracks = Arc::clone(tracks);
            let liked: Vec<String> = if only_liked { liked.to_vec() } else { Vec::new() };
            let ratings = if uses_rating { ratings.clone() } else { Ratings::new() };
            let plays = if self.sort_col == TrackSortColumn::Plays { plays.clone() } else { PlayCounts::new() };
            move || q.rows(&tracks, &liked, &ratings, &plays)
        })
    }

    /// Filters and sorts a playlist's rows (`(slot, track)`, slot = position in the playlist) by this table's
    /// column searches and sort; `#` is playlist order. Duplicates stay separate rows.
    pub fn sort_slots<'a>(&self, rows: Vec<(usize, &'a Track)>, ratings: &Ratings, plays: &PlayCounts) -> Vec<(usize, &'a Track)> {
        let (tq, aq, alq) = (self.title_query.trim().to_lowercase(), self.artist_query.trim().to_lowercase(), self.album_query.trim().to_lowercase());
        let mut keyed: Vec<(usize, &'a Track, String, u8)> = rows
            .into_iter()
            .filter(|(_, tr)| query_hit(tr, &tq, &aq, &alq))
            .map(|(slot, tr)| {
                let genre = if self.sort_col == TrackSortColumn::Genre { resolve_track_genre(tr) } else { String::new() };
                (slot, tr, genre, rating_in(ratings, &track_key(&tr.id)))
            })
            .collect();
        keyed.sort_by(|a, b| self.cmp_rows((a.0, a.1, &a.2, a.3, play_count(plays, a.1)), (b.0, b.1, &b.2, b.3, play_count(plays, b.1)), a.0.cmp(&b.0)));
        keyed.into_iter().map(|(slot, tr, _, _)| (slot, tr)).collect()
    }

    /// [`Self::sort_slots`] of a playlist's songs, as slots, cached like [`Self::visible_indices`] (pages redraw every frame).
    pub fn playlist_slots<'a>(
        &self,
        songs: &[String],
        rev: u64,
        ratings: &Ratings,
        plays: &PlayCounts,
        stats_rev: u64,
        lookup: impl Fn(&str) -> Option<&'a Track>,
    ) -> Arc<Vec<usize>> {
        let mut h = DefaultHasher::new();
        "playlist".hash(&mut h);
        songs.hash(&mut h);
        rev.hash(&mut h);
        self.sort_col.hash(&mut h);
        self.sort_asc.hash(&mut h);
        if matches!(self.sort_col, TrackSortColumn::Rating | TrackSortColumn::Plays) {
            stats_rev.hash(&mut h);
        }
        self.title_query.hash(&mut h);
        self.artist_query.hash(&mut h);
        self.album_query.hash(&mut h);
        let key = h.finish().max(1);
        if self.cache.borrow().list_key == key {
            return Arc::clone(&self.cache.borrow().indices);
        }
        let rows = songs.iter().enumerate().filter_map(|(slot, id)| lookup(id).map(|tr| (slot, tr))).collect();
        let arc = Arc::new(self.sort_slots(rows, ratings, plays).into_iter().map(|(slot, _)| slot).collect::<Vec<_>>());
        let mut cache = self.cache.borrow_mut();
        cache.list_key = key;
        cache.indices = Arc::clone(&arc);
        arc
    }

    /// One comparison for every table: `(position, track, resolved genre, rating, plays)`; `index_ord` is the `#` order.
    fn cmp_rows(&self, a: (usize, &Track, &str, u8, u32), b: (usize, &Track, &str, u8, u32), index_ord: Ordering) -> Ordering {
        cmp_rows(self.sort_col, self.sort_asc, a, b, index_ord)
    }

    #[cfg(test)]
    pub fn filter_and_sort<'a>(&self, tracks: &'a [Track], rev: u64, liked: &[String], ratings: &Ratings, plays: &PlayCounts) -> Vec<(usize, &'a Track)> {
        self.visible_indices(tracks, rev, liked, ratings, plays).iter().map(|&i| (i, &tracks[i])).collect()
    }
}

pub fn play_count(plays: &PlayCounts, tr: &Track) -> u32 {
    plays.get(&tr.id).copied().unwrap_or(0)
}

/// Column searches (already trimmed + lowercased); empty means no filter.
fn query_hit(tr: &Track, tq: &str, aq: &str, alq: &str) -> bool {
    (tq.is_empty() || contains_ci(&tr.title, tq)) && (aq.is_empty() || contains_ci(&tr.artist, aq)) && (alq.is_empty() || contains_ci(&tr.album, alq))
}

/// One comparison for every table: `(position, track, resolved genre, rating, plays)`; `index_ord` is the `#` order.
fn cmp_rows(
    sort_col: TrackSortColumn,
    sort_asc: bool,
    (ia, a, ga, ra, pa): (usize, &Track, &str, u8, u32),
    (ib, b, gb, rb, pb): (usize, &Track, &str, u8, u32),
    index_ord: Ordering,
) -> Ordering {
    let ord = match sort_col {
        TrackSortColumn::Index => index_ord,
        TrackSortColumn::Title => cmp_ci(&a.title, &b.title),
        TrackSortColumn::Duration => a.duration.total_cmp(&b.duration),
        TrackSortColumn::Artist => cmp_ci(&a.artist, &b.artist).then_with(|| cmp_ci(&a.album, &b.album)).then_with(|| cmp_ci(&a.title, &b.title)),
        TrackSortColumn::Album => cmp_ci(&a.album, &b.album).then_with(|| cmp_ci(&a.title, &b.title)),
        TrackSortColumn::Format => cmp_ci(&a.format, &b.format).then_with(|| b.sample_rate.cmp(&a.sample_rate)).then_with(|| b.bit_depth.cmp(&a.bit_depth)),
        TrackSortColumn::Genre => cmp_ci(ga, gb).then_with(|| cmp_ci(&a.title, &b.title)),
        // `sort_asc` (first click) means highest first; unrated stays last either way.
        TrackSortColumn::Rating => return cmp_rating(ra, rb, !sort_asc).then_with(|| ia.cmp(&ib)),
        // Like rating: the first click puts the most played on top.
        TrackSortColumn::Plays => pb.cmp(&pa),
    };
    let ordered = if sort_asc { ord } else { ord.reverse() };
    ordered.then_with(|| ia.cmp(&ib))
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
