use crate::rating::{Ratings, rating_in, sort_by_rating, track_key};
use orbis_types::{Track, format_clock};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistSort {
    #[default]
    Custom,
    Title,
    Artist,
    Duration,
    Rating,
}

impl PlaylistSort {
    pub fn next(self) -> Self {
        match self {
            Self::Custom => Self::Title,
            Self::Title => Self::Artist,
            Self::Artist => Self::Duration,
            Self::Duration => Self::Rating,
            Self::Rating => Self::Custom,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Custom => "playlist.sort_custom",
            Self::Title => "playlist.sort_title",
            Self::Artist => "playlist.sort_artist",
            Self::Duration => "playlist.sort_duration",
            Self::Rating => "playlist.sort_rating",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlaylistViewState {
    pub sort: PlaylistSort,
    pub filter: String,
    pub filter_active: bool,
    pub renaming: bool,
    pub rename_buf: String,
    pub add_drawer_open: bool,
    pub add_query: String,
    pub header_menu_open: bool,
    pub row_menu_idx: Option<usize>,
    /// Live row drag: (source song index, insertion gap 0..=len). Stale once the drag ends; gate on `has_active_drag`.
    pub drag: Option<(usize, usize)>,
}

impl PlaylistViewState {
    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open || self.row_menu_idx.is_some()
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
        self.row_menu_idx = None;
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.close_menus();
        self.filter_active = false;
        self.renaming = false;
        self.rename_buf.clear();
        self.add_drawer_open = false;
        self.add_query.clear();
    }

    pub fn reset_for_playlist(&mut self) {
        self.reset_transient();
        self.filter.clear();
        self.sort = PlaylistSort::Custom;
    }
}

/// Destination index for `move_playlist_track` when a row taken from `from` is dropped into
/// insertion `gap` (0 = before the first row). `None` when the drop would not move anything.
pub fn drop_target(from: usize, gap: usize) -> Option<usize> {
    let to = if gap > from { gap - 1 } else { gap };
    (to != from).then_some(to)
}

pub fn resolve_playlist_rows<'a>(
    song_ids: &[String],
    sort: PlaylistSort,
    query: &str,
    ratings: &Ratings,
    lookup: impl Fn(&str) -> Option<&'a Track>,
) -> Vec<(usize, &'a Track)> {
    let q = query.trim().to_lowercase();
    let mut rows: Vec<(usize, &'a Track)> = song_ids
        .iter()
        .enumerate()
        .filter_map(|(idx, id)| lookup(id).map(|tr| (idx, tr)))
        .filter(|(_, tr)| {
            q.is_empty()
                || tr.title.to_lowercase().contains(&q)
                || tr.artist.to_lowercase().contains(&q)
                || tr.album.to_lowercase().contains(&q)
        })
        .collect();

    match sort {
        PlaylistSort::Custom => {}
        PlaylistSort::Rating => sort_by_rating(&mut rows, |(_, tr)| rating_in(ratings, &track_key(&tr.id))),
        PlaylistSort::Title => rows.sort_by(|(ia, a), (ib, b)| {
            a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| ia.cmp(ib))
        }),
        PlaylistSort::Artist => rows.sort_by(|(ia, a), (ib, b)| {
            a.artist.to_lowercase().cmp(&b.artist.to_lowercase())
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| ia.cmp(ib))
        }),
        PlaylistSort::Duration => rows.sort_by(|(ia, a), (ib, b)| {
            a.duration.total_cmp(&b.duration).then_with(|| ia.cmp(ib))
        }),
    }
    rows
}

pub fn filter_add_candidates<'a>(tracks: &'a [Track], existing: &[String], query: &str, limit: usize) -> Vec<(&'a Track, bool)> {
    let in_pl: HashSet<&str> = existing.iter().map(String::as_str).collect();
    let q = query.trim().to_lowercase();
    let mut out: Vec<(&'a Track, bool)> = tracks
        .iter()
        .filter(|tr| {
            q.is_empty()
                || tr.title.to_lowercase().contains(&q)
                || tr.artist.to_lowercase().contains(&q)
                || tr.album.to_lowercase().contains(&q)
        })
        .map(|tr| (tr, in_pl.contains(tr.id.as_str())))
        .collect();
    out.sort_by_key(|(_, already)| *already);
    out.truncate(limit);
    out
}

pub fn format_playlist_duration(tracks: &[&Track]) -> String {
    let total = tracks.iter().map(|t| t.duration.max(0.0)).sum::<f64>().round() as u64;
    if total >= 3600 { format!("{}h {:02}m", total / 3600, (total % 3600) / 60) } else { format_clock(total as f64) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::t;
    use orbis_types::LocaleId;
    use std::path::PathBuf;

    #[test]
    fn drop_gap_maps_to_move_target() {
        assert_eq!(drop_target(2, 2), None);
        assert_eq!(drop_target(2, 3), None);
        assert_eq!(drop_target(2, 0), Some(0));
        assert_eq!(drop_target(0, 5), Some(4));
        assert_eq!(drop_target(3, 1), Some(1));
    }

    fn mk(id: &str, title: &str, artist: &str, dur: f64) -> Track {
        Track {
            id: id.into(), title: title.into(), album: "Session".into(), artist: artist.into(),
            genre: "Jazz".into(), duration: dur, sample_rate: 96_000, bit_depth: 24,
            format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: vec![64; 8],
            cover_path: None, audio_path: PathBuf::from("demo.flac"),
        }
    }

    #[test]
    fn resolves_sorts_filters_and_ranks_candidates() {
        let tracks = vec![mk("1", "So What", "Miles", 240.0), mk("2", "Blue", "Bill", 180.0), mk("3", "Autumn", "Chet", 200.0)];
        let ids = vec!["1".into(), "2".into()];
        let lookup = |id: &str| tracks.iter().find(|t| t.id == id);
        let none = Ratings::new();

        let custom = resolve_playlist_rows(&ids, PlaylistSort::Custom, "", &none, lookup);
        assert_eq!(custom.iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["1", "2"]);
        let by_title = resolve_playlist_rows(&ids, PlaylistSort::Title, "", &none, lookup);
        assert_eq!(by_title.iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["2", "1"]);
        let filtered = resolve_playlist_rows(&ids, PlaylistSort::Custom, "miles", &none, lookup);
        let rated: Ratings = [(track_key("1"), 2), (track_key("3"), 5)].into_iter().collect();
        let ids3 = vec!["1".into(), "2".into(), "3".into()];
        let by_rating = resolve_playlist_rows(&ids3, PlaylistSort::Rating, "", &rated, lookup);
        assert_eq!(by_rating.iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["3", "1", "2"]);
        assert_eq!(filtered.len(), 1);

        let cands = filter_add_candidates(&tracks, &ids, "", 8);
        assert_eq!(cands[0].0.id, "3");
        assert!(!cands[0].1);
        assert!(cands[1].1);
    }

    #[test]
    fn all_playlist_locale_keys_resolve_across_locales() {
        let keys = [
            "playlist.badge", "playlist.sort_custom", "playlist.sort_title",
            "playlist.sort_artist", "playlist.sort_duration", "playlist.sort_rating", "playlist.add_tracks",
            "playlist.add_placeholder", "playlist.add_btn", "playlist.added_btn",
            "playlist.done_adding", "playlist.rename", "playlist.rename_hint",
            "playlist.duplicate", "playlist.remove_dupes", "playlist.delete",
            "playlist.remove_track", "playlist.empty_title", "playlist.empty_desc",
            "playlist.empty_filtered", "playlist.no_candidates",
            "playlist.toast_renamed", "playlist.toast_duplicated",
            "playlist.toast_deleted", "playlist.toast_removed_track",
            "playlist.toast_no_dupes", "playlist.toast_deduped",
            "playlist.toast_queued_all",
        ];
        for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
            for key in keys {
                assert_ne!(t(loc, key), key, "missing locale key {key} for {loc:?}");
            }
        }
    }
}
