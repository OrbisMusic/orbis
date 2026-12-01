use crate::library_logic::track_matches_query;
use crate::tracks::TracksViewState;
use crate::library_logic::KeyedCache;
use orbis_types::Track;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FavoritesTab {
    #[default]
    All,
    Tracks,
    Albums,
    Mixes,
}

#[derive(Debug, Clone)]
pub struct FavoritesViewState {
    pub tab: FavoritesTab,
    /// Album / mix tabs' text filter; the tracks table filters by column instead.
    pub filter: String,
    pub filter_active: bool,
    pub visible_limit: usize,
    /// The liked-tracks table: same sort, column search and columns as the Tracks page, own state.
    pub table: TracksViewState,
    /// Liked track positions (newest first) and their albums, all and filtered; keyed on catalog, likes, filter.
    pub tracks_cache: KeyedCache<Vec<usize>>,
    pub albums_cache: KeyedCache<Vec<FavoriteAlbum>>,
    pub filtered_albums_cache: KeyedCache<Vec<FavoriteAlbum>>,
    pub albums_window: crate::tracks::page_rows::RowWindow,
}

impl Default for FavoritesViewState {
    fn default() -> Self {
        Self {
            tab: FavoritesTab::default(),
            filter: String::new(),
            filter_active: false,
            visible_limit: 0,
            table: TracksViewState::liked_table(),
            tracks_cache: Default::default(),
            albums_cache: Default::default(),
            filtered_albums_cache: Default::default(),
            albums_window: Default::default(),
        }
    }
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

pub struct FavoriteAlbum {
    pub key: String,
    /// Position in the library of the album's newest-liked track.
    pub lead: usize,
    pub liked_count: usize,
    pub track_ids: Arc<[String]>,
}

/// Positions of the liked tracks, newest-liked first, with optional search filtering.
pub fn collect_favorite_tracks(tracks: &[Track], track_index: &HashMap<String, usize>, liked_ids: &[String], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    liked_ids
        .iter()
        .rev()
        .filter_map(|id| track_index.get(id).copied().filter(|&i| i < tracks.len()))
        .filter(|&i| q.is_empty() || track_matches_query(&tracks[i], &q))
        .collect()
}

/// Groups liked tracks into unique albums, preserving first-seen order and counting liked tracks per album.
pub fn collect_favorite_albums(tracks: &[Track], fav: &[usize]) -> Vec<FavoriteAlbum> {
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, usize, Vec<String>)> = Vec::new();
    for &i in fav {
        let tr = &tracks[i];
        let key = tr.cluster_key();
        match by_key.get(&key) {
            Some(&g) => groups[g].2.push(tr.id.clone()),
            None => {
                by_key.insert(key.clone(), groups.len());
                groups.push((key, i, vec![tr.id.clone()]));
            }
        }
    }
    groups.into_iter().map(|(key, lead, ids)| FavoriteAlbum { key, lead, liked_count: ids.len(), track_ids: ids.into() }).collect()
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
    fn collects_filters_and_groups_favorite_tracks() {
        let tracks = vec![
            sample_track("t1", "Zeta", "Miles", "Kind of Blue", 240.0),
            sample_track("t2", "Alpha", "Miles", "Kind of Blue", 180.0),
            sample_track("t3", "Orbit", "Ryuichi", "Async", 320.0),
        ];
        let idx: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let liked = vec!["t1".into(), "t3".into(), "t2".into()];

        let recent = collect_favorite_tracks(&tracks, &idx, &liked, "");
        assert_eq!(recent.iter().map(|&i| tracks[i].id.as_str()).collect::<Vec<_>>(), vec!["t2", "t3", "t1"]);

        let filtered = collect_favorite_tracks(&tracks, &idx, &liked, "ryuichi");
        assert_eq!(filtered.len(), 1);
        assert_eq!(tracks[filtered[0]].id, "t3");

        let albums = collect_favorite_albums(&tracks, &recent);
        assert_eq!(albums.len(), 2);
        assert_eq!(albums[0].liked_count, 2);
        assert_eq!(format_total_duration(3725.0), "1h 02m");
        assert_eq!(format_total_duration(185.0), "3m 05s");
    }
}
