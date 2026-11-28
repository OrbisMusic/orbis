use crate::library_logic::{cmp_ci, track_matches_query};
use crate::rating::{Ratings, rating_in, sort_by_rating, track_key};
use orbis_types::Track;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FavoritesTab {
    #[default]
    All,
    Tracks,
    Albums,
    Mixes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FavoritesSort {
    #[default]
    Recent,
    Title,
    Artist,
    Duration,
    Rating,
}

impl FavoritesSort {
    pub fn next(self) -> Self {
        match self {
            Self::Recent => Self::Title,
            Self::Title => Self::Artist,
            Self::Artist => Self::Duration,
            Self::Duration => Self::Rating,
            Self::Rating => Self::Recent,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Recent => "favs.sort_recent",
            Self::Title => "favs.sort_title",
            Self::Artist => "favs.sort_artist",
            Self::Duration => "favs.sort_duration",
            Self::Rating => "favs.sort_rating",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FavoritesViewState {
    pub tab: FavoritesTab,
    pub sort: FavoritesSort,
    pub filter: String,
    pub filter_active: bool,
    pub visible_limit: usize,
}

impl FavoritesViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn visible_cap(&self) -> usize {
        if self.visible_limit == 0 { 100 } else { self.visible_limit }
    }
}

pub struct FavoriteAlbum<'a> {
    pub key: String,
    pub lead: &'a Track,
    pub liked_count: usize,
    pub track_ids: Vec<String>,
}

/// Resolves liked tracks in the requested order (newest-liked first for `Recent`) with optional search filtering.
pub fn collect_favorite_tracks<'a>(
    tracks: &'a [Track],
    track_index: &HashMap<String, usize>,
    liked_ids: &[String],
    query: &str,
    sort: FavoritesSort,
    ratings: &Ratings,
) -> Vec<&'a Track> {
    let q = query.trim().to_lowercase();
    let mut list: Vec<&'a Track> = liked_ids
        .iter()
        .rev()
        .filter_map(|id| track_index.get(id).and_then(|&idx| tracks.get(idx)))
        .filter(|tr| q.is_empty() || track_matches_query(tr, &q))
        .collect();

    match sort {
        FavoritesSort::Recent => {}
        FavoritesSort::Rating => sort_by_rating(&mut list, |tr| rating_in(ratings, &track_key(&tr.id))),
        FavoritesSort::Title => list.sort_by(|a, b| cmp_ci(&a.title, &b.title)),
        FavoritesSort::Artist => list.sort_by(|a, b| {
            cmp_ci(&a.artist, &b.artist).then_with(|| cmp_ci(&a.title, &b.title))
        }),
        FavoritesSort::Duration => list.sort_by(|a, b| b.duration.total_cmp(&a.duration)),
    }
    list
}

/// Groups liked tracks into unique albums, preserving first-seen order and counting liked tracks per album.
pub fn collect_favorite_albums<'a>(fav_tracks: &[&'a Track]) -> Vec<FavoriteAlbum<'a>> {
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<FavoriteAlbum<'a>> = Vec::new();
    for &tr in fav_tracks {
        let key = tr.cluster_key();
        if let Some(&idx) = by_key.get(&key) {
            out[idx].liked_count += 1;
            out[idx].track_ids.push(tr.id.clone());
        } else {
            by_key.insert(key.clone(), out.len());
            out.push(FavoriteAlbum {
                key,
                lead: tr,
                liked_count: 1,
                track_ids: vec![tr.id.clone()],
            });
        }
    }
    out
}

pub fn format_total_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_track(id: &str, title: &str, artist: &str, album: &str, dur: f64) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: album.into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: dur,
            format: "FLAC".into(),
            bit_depth: 24,
            sample_rate: 96_000,
            is_dsd: false,
            is_lossy: false,
            wave: vec![100, 180],
            cover_path: None,
            audio_path: PathBuf::from("test.flac"),
        }
    }

    #[test]
    fn collects_sorts_filters_and_groups_favorite_tracks() {
        let tracks = vec![
            sample_track("t1", "Zeta", "Miles", "Kind of Blue", 240.0),
            sample_track("t2", "Alpha", "Miles", "Kind of Blue", 180.0),
            sample_track("t3", "Orbit", "Ryuichi", "Async", 320.0),
        ];
        let idx: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let liked = vec!["t1".into(), "t3".into(), "t2".into()];

        let recent = collect_favorite_tracks(&tracks, &idx, &liked, "", FavoritesSort::Recent, &Ratings::new());
        assert_eq!(recent.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["t2", "t3", "t1"]);

        let by_title = collect_favorite_tracks(&tracks, &idx, &liked, "", FavoritesSort::Title, &Ratings::new());
        assert_eq!(by_title.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["t2", "t3", "t1"]);

        let filtered = collect_favorite_tracks(&tracks, &idx, &liked, "ryuichi", FavoritesSort::Recent, &Ratings::new());
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "t3");

        let rated: Ratings = [(track_key("t1"), 4), (track_key("t3"), 5)].into_iter().collect();
        let by_rating = collect_favorite_tracks(&tracks, &idx, &liked, "", FavoritesSort::Rating, &rated);
        assert_eq!(by_rating.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["t3", "t1", "t2"]);

        let albums = collect_favorite_albums(&recent);
        assert_eq!(albums.len(), 2);
        assert_eq!(albums[0].liked_count, 2);
        assert_eq!(format_total_duration(3725.0), "1h 02m");
        assert_eq!(format_total_duration(185.0), "3m 05s");
    }
}
