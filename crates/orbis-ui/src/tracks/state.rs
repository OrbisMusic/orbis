use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::cmp_ci;
use crate::state::ActiveNav;
use orbis_types::{AlbumGraphDetails, Track};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TrackSortColumn { Index, Title, Duration, #[default] Artist, Album, Format, Genre }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFilterColumn { Title, Artist, Album }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TracksPopover { PlayMenu, Columns }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackDetailTab { #[default] Tracks, Credits }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackColumnVisibility { pub index: bool, pub length: bool, pub artist: bool, pub album: bool, pub format: bool, pub genre: bool }

impl Default for TrackColumnVisibility {
    fn default() -> Self { Self { index: true, length: true, artist: true, album: true, format: true, genre: false } }
}

#[derive(Debug, Clone, Default)]
pub(super) struct TracksCache {
    pub(super) list_key: u64,
    pub(super) indices: Arc<Vec<usize>>,
    pub(super) facet_key: u64,
    pub(super) formats: Vec<(String, usize)>,
    pub(super) genres: Vec<(String, usize)>,
    pub(super) sib_key: (u64, String),
    pub(super) siblings: Arc<Vec<usize>>,
    pub(super) graph_id: String,
    pub(super) graph: Option<Arc<AlbumGraphDetails>>,
}

#[derive(Debug, Clone)]
pub struct TracksViewState {
    pub sort_col: TrackSortColumn,
    pub sort_asc: bool,
    pub focus_open: bool,
    pub favorites_only: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub title_query: String,
    pub artist_query: String,
    pub album_query: String,
    pub active_search: Option<TrackFilterColumn>,
    pub popover: Option<TracksPopover>,
    pub columns: TrackColumnVisibility,
    pub selected_track: Option<String>,
    pub detail_tab: TrackDetailTab,
    pub detail_return_nav: Option<ActiveNav>,
    pub(super) cache: RefCell<TracksCache>,
}

impl Default for TracksViewState {
    fn default() -> Self {
        Self {
            sort_col: TrackSortColumn::Artist, sort_asc: true, focus_open: false, favorites_only: false,
            focus_format: None, focus_genre: None,
            title_query: String::new(), artist_query: String::new(), album_query: String::new(),
            active_search: None, popover: None, columns: TrackColumnVisibility::default(),
            selected_track: None, detail_tab: TrackDetailTab::Tracks, detail_return_nav: None,
            cache: RefCell::new(TracksCache::default()),
        }
    }
}

impl TracksViewState {
    pub fn toggle_sort(&mut self, col: TrackSortColumn) {
        if self.sort_col == col { self.sort_asc = !self.sort_asc; } else { self.sort_col = col; self.sort_asc = true; }
    }

    pub fn close_popovers(&mut self) { self.popover = None; }
    pub fn toggle_popover(&mut self, kind: TracksPopover) { self.popover = if self.popover == Some(kind) { None } else { Some(kind) }; }
    pub fn invalidate_cache(&self) { *self.cache.borrow_mut() = TracksCache::default(); }

    pub fn query_for(&self, col: TrackFilterColumn) -> &str {
        match col {
            TrackFilterColumn::Title => &self.title_query,
            TrackFilterColumn::Artist => &self.artist_query,
            TrackFilterColumn::Album => &self.album_query,
        }
    }

    pub fn query_mut(&mut self, col: TrackFilterColumn) -> &mut String {
        match col {
            TrackFilterColumn::Title => &mut self.title_query,
            TrackFilterColumn::Artist => &mut self.artist_query,
            TrackFilterColumn::Album => &mut self.album_query,
        }
    }

    pub fn has_active_filters(&self) -> bool {
        self.favorites_only || self.focus_format.is_some() || self.focus_genre.is_some()
            || !self.title_query.trim().is_empty()
            || !self.artist_query.trim().is_empty()
            || !self.album_query.trim().is_empty()
    }

    pub fn clear_filters(&mut self) {
        self.favorites_only = false;
        self.focus_format = None;
        self.focus_genre = None;
        self.title_query.clear();
        self.artist_query.clear();
        self.album_query.clear();
        self.active_search = None;
    }

    pub(super) fn tracks_fingerprint(tracks: &[Track]) -> u64 {
        let mut h = DefaultHasher::new();
        tracks.len().hash(&mut h);
        if let Some(first) = tracks.first() { first.id.hash(&mut h); }
        if let Some(last) = tracks.last() { last.id.hash(&mut h); }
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
        if self.favorites_only { liked.hash(&mut h); }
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
                if self.favorites_only && !liked_set.contains(tr.id.as_str()) { return false; }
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
                TrackSortColumn::Index => ia.cmp(&ib),
                TrackSortColumn::Title => cmp_ci(&a.title, &b.title),
                TrackSortColumn::Duration => a.duration.total_cmp(&b.duration),
                TrackSortColumn::Artist => cmp_ci(&a.artist, &b.artist).then_with(|| cmp_ci(&a.album, &b.album)).then_with(|| cmp_ci(&a.title, &b.title)),
                TrackSortColumn::Album => cmp_ci(&a.album, &b.album).then_with(|| cmp_ci(&a.title, &b.title)),
                TrackSortColumn::Format => cmp_ci(&a.format, &b.format).then_with(|| b.sample_rate.cmp(&a.sample_rate)).then_with(|| b.bit_depth.cmp(&a.bit_depth)),
                TrackSortColumn::Genre => cmp_ci(&pre_genres[ia], &pre_genres[ib]).then_with(|| cmp_ci(&a.title, &b.title)),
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

    pub fn filter_and_sort<'a>(&self, tracks: &'a [Track], liked: &[String]) -> Vec<(usize, &'a Track)> {
        self.visible_indices(tracks, liked).iter().map(|&i| (i, &tracks[i])).collect()
    }
}

pub fn format_spec_label(t: &Track) -> (String, String) {
    if t.is_dsd {
        return (t.format.to_uppercase(), format!("{:.1} MHz", f64::from(t.sample_rate) / 1_000_000.0));
    }
    let khz = f64::from(t.sample_rate) / 1000.0;
    let khz_str = if khz.fract().abs() < 0.05 { format!("{khz:.0}k") } else { format!("{khz:.1}k") };
    let detail = if t.is_lossy { khz_str } else { format!("{}/{khz_str}", t.bit_depth) };
    (t.format.to_uppercase(), detail)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
