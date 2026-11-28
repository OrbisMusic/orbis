use super::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::cmp_ci;
use orbis_types::Track;
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

impl TracksViewState {
    fn tracks_fingerprint(tracks: &[Track]) -> u64 {
        let mut h = DefaultHasher::new();
        tracks.len().hash(&mut h);
        if let Some(first) = tracks.first() {
            first.id.hash(&mut h);
        }
        if let Some(last) = tracks.last() {
            last.id.hash(&mut h);
        }
        h.finish()
    }

    pub fn focus_facets(&self, tracks: &[Track]) -> (Vec<(String, usize)>, Vec<(String, usize)>) {
        let key = Self::tracks_fingerprint(tracks).max(1);
        let mut cache = self.cache.borrow_mut();
        if cache.facet_key == key {
            return (cache.formats.clone(), cache.genres.clone());
        }
        let mut format_counts = BTreeMap::<String, usize>::new();
        let mut genre_counts = BTreeMap::<String, usize>::new();
        for tr in tracks {
            *format_counts.entry(tr.format.to_uppercase()).or_insert(0) += 1;
            *genre_counts.entry(resolve_track_genre(tr)).or_insert(0) += 1;
        }
        let mut genres: Vec<(String, usize)> = genre_counts.into_iter().collect();
        genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        genres.truncate(10);
        cache.formats = format_counts.into_iter().collect();
        cache.genres = genres;
        cache.facet_key = key;
        (cache.formats.clone(), cache.genres.clone())
    }

    pub fn visible_indices(&self, tracks: &[Track], liked: &[String]) -> Arc<Vec<usize>> {
        let mut h = DefaultHasher::new();
        Self::tracks_fingerprint(tracks).hash(&mut h);
        self.sort_col.hash(&mut h);
        self.sort_asc.hash(&mut h);
        self.favorites_only.hash(&mut h);
        if self.favorites_only {
            liked.hash(&mut h);
        }
        self.focus_format.hash(&mut h);
        self.focus_genre.hash(&mut h);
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

        let liked_set: HashSet<&str> = if self.favorites_only {
            liked.iter().map(String::as_str).collect()
        } else {
            HashSet::new()
        };
        let (tq, aq, alq) = (
            self.title_query.trim().to_lowercase(),
            self.artist_query.trim().to_lowercase(),
            self.album_query.trim().to_lowercase(),
        );
        let mut indices: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter(|(_, tr)| {
                if self.favorites_only && !liked_set.contains(tr.id.as_str()) {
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
                if !tq.is_empty() && !tr.title.to_lowercase().contains(&tq) {
                    return false;
                }
                if !aq.is_empty() && !tr.artist.to_lowercase().contains(&aq) {
                    return false;
                }
                if !alq.is_empty() && !tr.album.to_lowercase().contains(&alq) {
                    return false;
                }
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
                TrackSortColumn::Index => ia.cmp(&ib),
                TrackSortColumn::Title => cmp_ci(&a.title, &b.title),
                TrackSortColumn::Duration => a.duration.total_cmp(&b.duration),
                TrackSortColumn::Artist => cmp_ci(&a.artist, &b.artist)
                    .then_with(|| cmp_ci(&a.album, &b.album))
                    .then_with(|| cmp_ci(&a.title, &b.title)),
                TrackSortColumn::Album => {
                    cmp_ci(&a.album, &b.album).then_with(|| cmp_ci(&a.title, &b.title))
                }
                TrackSortColumn::Format => cmp_ci(&a.format, &b.format)
                    .then_with(|| b.sample_rate.cmp(&a.sample_rate))
                    .then_with(|| b.bit_depth.cmp(&a.bit_depth)),
                TrackSortColumn::Genre => cmp_ci(&pre_genres[ia], &pre_genres[ib])
                    .then_with(|| cmp_ci(&a.title, &b.title)),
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

    pub fn filter_and_sort<'a>(
        &self,
        tracks: &'a [Track],
        liked: &[String],
    ) -> Vec<(usize, &'a Track)> {
        self.visible_indices(tracks, liked)
            .iter()
            .map(|&i| (i, &tracks[i]))
            .collect()
    }
}
