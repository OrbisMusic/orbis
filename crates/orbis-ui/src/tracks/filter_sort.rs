use super::state::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::cmp_ci;
use crate::rating::{Ratings, cmp_rating, rating_in, track_key};
use orbis_types::Track;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

impl TracksViewState {
    pub fn visible_indices(&self, tracks: &[Track], liked: &[String], ratings: &Ratings) -> Arc<Vec<usize>> {
        let uses_rating = self.sort_col == TrackSortColumn::Rating || self.min_rating > 0;
        let mut h = DefaultHasher::new();
        Self::tracks_fingerprint(tracks).hash(&mut h);
        self.sort_col.hash(&mut h);
        self.sort_asc.hash(&mut h);
        let only_liked = self.favorites_only || self.liked_table;
        self.favorites_only.hash(&mut h);
        self.liked_table.hash(&mut h);
        self.only_artist.hash(&mut h);
        self.only_album.hash(&mut h);
        self.local_only.hash(&mut h);
        if only_liked { liked.hash(&mut h); }
        self.focus_format.hash(&mut h);
        self.focus_genre.hash(&mut h);
        self.min_rating.hash(&mut h);
        if uses_rating { ratings.hash(&mut h); }
        self.title_query.hash(&mut h);
        self.artist_query.hash(&mut h);
        self.album_query.hash(&mut h);
        let key = h.finish().max(1);

        {
            let cache = self.cache.borrow();
            if cache.list_key == key {
                return Arc::clone(&cache.indices);
            }
        }

        let liked_set: HashSet<&str> = if only_liked {
            liked.iter().map(String::as_str).collect()
        } else {
            HashSet::new()
        };
        // `liked` is oldest-first; the liked table's `#` order is newest-liked first.
        let like_rank: HashMap<&str, usize> = if self.liked_table {
            liked.iter().rev().enumerate().map(|(i, id)| (id.as_str(), i)).collect()
        } else {
            HashMap::new()
        };
        let (tq, aq, alq) = (
            self.title_query.trim().to_lowercase(),
            self.artist_query.trim().to_lowercase(),
            self.album_query.trim().to_lowercase(),
        );
        let pre_ratings: Vec<u8> = if uses_rating {
            tracks.iter().map(|tr| rating_in(ratings, &track_key(&tr.id))).collect()
        } else {
            Vec::new()
        };
        let skip_non_local = self.local_only && tracks.iter().any(|t| t.id.starts_with("local-"));
        let mut indices: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter(|&(i, tr)| {
                if self.min_rating > 0 && pre_ratings[i] < self.min_rating { return false; }
                if only_liked && !liked_set.contains(tr.id.as_str()) { return false; }
                if self.only_artist.as_ref().is_some_and(|k| crate::artists::state::artist_key(&tr.artist) != *k) { return false; }
                if self.only_album.as_ref().is_some_and(|k| tr.cluster_key() != *k) { return false; }
                if skip_non_local && !tr.id.starts_with("local-") { return false; }
                if let Some(fmt) = self.focus_format.as_deref() {
                    let ok = match fmt {
                        "lossless" => !tr.is_lossy,
                        "hires" => tr.sample_rate >= 88_200 || tr.bit_depth >= 24 || tr.is_dsd,
                        other => tr.format.eq_ignore_ascii_case(other),
                    };
                    if !ok { return false; }
                }
                if let Some(genre) = self.focus_genre.as_deref()
                    && !resolve_track_genre(tr).eq_ignore_ascii_case(genre)
                {
                    return false;
                }
                if !tq.is_empty() && !tr.title.to_lowercase().contains(&tq) { return false; }
                if !aq.is_empty() && !tr.artist.to_lowercase().contains(&aq) { return false; }
                if !alq.is_empty() && !tr.album.to_lowercase().contains(&alq) { return false; }
                true
            })
            .map(|(i, _)| i)
            .collect();

        let pre_genres: Vec<String> = if self.sort_col == TrackSortColumn::Genre {
            tracks.iter().map(resolve_track_genre).collect()
        } else {
            Vec::new()
        };

        indices.sort_by(|&ia, &ib| {
            let (a, b) = (&tracks[ia], &tracks[ib]);
            let ord = match self.sort_col {
                TrackSortColumn::Index if self.liked_table => like_rank[a.id.as_str()].cmp(&like_rank[b.id.as_str()]),
                TrackSortColumn::Index => ia.cmp(&ib),
                TrackSortColumn::Title => cmp_ci(&a.title, &b.title),
                TrackSortColumn::Duration => a.duration.total_cmp(&b.duration),
                TrackSortColumn::Artist => cmp_ci(&a.artist, &b.artist).then_with(|| cmp_ci(&a.album, &b.album)).then_with(|| cmp_ci(&a.title, &b.title)),
                TrackSortColumn::Album => cmp_ci(&a.album, &b.album).then_with(|| cmp_ci(&a.title, &b.title)),
                TrackSortColumn::Format => cmp_ci(&a.format, &b.format).then_with(|| b.sample_rate.cmp(&a.sample_rate)).then_with(|| b.bit_depth.cmp(&a.bit_depth)),
                TrackSortColumn::Genre => cmp_ci(&pre_genres[ia], &pre_genres[ib]).then_with(|| cmp_ci(&a.title, &b.title)),
                // `sort_asc` (first click) means highest first; unrated stays last either way.
                TrackSortColumn::Rating => return cmp_rating(pre_ratings[ia], pre_ratings[ib], !self.sort_asc).then_with(|| ia.cmp(&ib)),
            };
            let ordered = if self.sort_asc { ord } else { ord.reverse() };
            ordered.then_with(|| ia.cmp(&ib))
        });

        let arc = Arc::new(indices);
        let mut cache = self.cache.borrow_mut();
        cache.list_key = key;
        cache.indices = Arc::clone(&arc);
        arc
    }

    pub fn filter_and_sort<'a>(&self, tracks: &'a [Track], liked: &[String], ratings: &Ratings) -> Vec<(usize, &'a Track)> {
        self.visible_indices(tracks, liked, ratings).iter().map(|&i| (i, &tracks[i])).collect()
    }
}
