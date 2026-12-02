use super::state::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::{cmp_ci, contains_ci};
use crate::rating::{Ratings, cmp_rating, rating_in, track_key};
use orbis_types::Track;
use std::cmp::Ordering;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Track id -> lifetime plays (`PersistedSession::play_counts`).
pub type PlayCounts = std::collections::BTreeMap<String, u32>;

impl TracksViewState {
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

    /// [`Self::sort_slots`] of a playlist's songs, as slots, cached on its inputs (pages redraw every frame).
    pub fn playlist_slots<'a>(
        &self,
        songs: &[String],
        rev: u64,
        ratings: &Ratings,
        plays: &PlayCounts,
        stats_rev: u64,
        lookup: impl Fn(&str) -> Option<&'a Track>,
    ) -> Arc<Vec<usize>> {
        // Rows by id land after the first look-up: how many were found is part of the key.
        let rows: Vec<(usize, &'a Track)> = songs.iter().enumerate().filter_map(|(slot, id)| lookup(id).map(|tr| (slot, tr))).collect();
        let mut h = DefaultHasher::new();
        "playlist".hash(&mut h);
        songs.hash(&mut h);
        rows.len().hash(&mut h);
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

}

pub fn play_count(plays: &PlayCounts, tr: &Track) -> u32 {
    plays.get(&tr.id).copied().unwrap_or(0)
}

/// Column searches (already trimmed + lowercased); empty means no filter.
pub(super) fn query_hit(tr: &Track, tq: &str, aq: &str, alq: &str) -> bool {
    (tq.is_empty() || contains_ci(&tr.title, tq)) && (aq.is_empty() || contains_ci(&tr.artist, aq)) && (alq.is_empty() || contains_ci(&tr.album, alq))
}

/// One comparison for every table: `(position, track, resolved genre, rating, plays)`; `index_ord` is the `#` order.
pub(super) fn cmp_rows(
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
