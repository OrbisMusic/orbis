use crate::rating::Ratings;
use crate::tracks::TracksViewState;
use orbis_types::{Track, format_clock};
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct PlaylistViewState {
    pub renaming: bool,
    pub rename_buf: String,
    pub add_drawer_open: bool,
    pub add_query: String,
    pub header_menu_open: bool,
    pub row_menu_idx: Option<usize>,
    /// Live row drag: (source song index, insertion gap 0..=len). Stale once the drag ends; gate on `has_active_drag`.
    pub drag: Option<(usize, usize)>,
    /// Add-drawer suggestions as (track position, already in playlist), keyed on catalog, query and playlist.
    pub add_cache: crate::library_logic::KeyedCache<Vec<(usize, bool)>>,
}

impl PlaylistViewState {
    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open || self.row_menu_idx.is_some()
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
        self.row_menu_idx = None;
    }

    pub fn reset_transient(&mut self) {
        self.close_menus();
        self.renaming = false;
        self.rename_buf.clear();
        self.add_drawer_open = false;
        self.add_query.clear();
    }
}

/// Destination index for `move_playlist_track` when a row taken from `from` is dropped into
/// insertion `gap` (0 = before the first row). `None` when the drop would not move anything.
pub fn drop_target(from: usize, gap: usize) -> Option<usize> {
    let to = if gap > from { gap - 1 } else { gap };
    (to != from).then_some(to)
}

/// The open playlist's rows, `(position in playlist, track)`, through the playlist table's column search and sort.
pub fn resolve_playlist_rows<'a>(
    song_ids: &[String],
    table: &TracksViewState,
    ratings: &Ratings,
    plays: &crate::tracks::PlayCounts,
    lookup: impl Fn(&str) -> Option<&'a Track>,
) -> Vec<(usize, &'a Track)> {
    let rows = song_ids.iter().enumerate().filter_map(|(idx, id)| lookup(id).map(|tr| (idx, tr))).collect();
    table.sort_slots(rows, ratings, plays)
}

/// The first `limit` matches of `query` as (track position, already in playlist): new tracks first, both in
/// library order. Stops as soon as `limit` new tracks are found instead of collecting and sorting every match.
pub fn filter_add_candidates(tracks: &[Track], existing: &[String], query: &str, limit: usize) -> Vec<(usize, bool)> {
    let in_pl: HashSet<&str> = existing.iter().map(String::as_str).collect();
    let q = query.trim().to_lowercase();
    let (mut fresh, mut already) = (Vec::new(), Vec::new());
    for (i, tr) in tracks.iter().enumerate() {
        if fresh.len() == limit {
            break;
        }
        let hit = q.is_empty()
            || crate::library_logic::contains_ci(&tr.title, &q)
            || crate::library_logic::contains_ci(&tr.artist, &q)
            || crate::library_logic::contains_ci(&tr.album, &q);
        if !hit {
            continue;
        }
        if !in_pl.contains(tr.id.as_str()) {
            fresh.push((i, false));
        } else if already.len() < limit {
            already.push((i, true));
        }
    }
    fresh.extend(already);
    fresh.truncate(limit);
    fresh
}

pub fn format_playlist_duration(tracks: &[&Track]) -> String {
    let total = tracks.iter().map(|t| t.duration.max(0.0)).sum::<f64>().round() as u64;
    if total >= 3600 { format!("{}h {:02}m", total / 3600, (total % 3600) / 60) } else { format_clock(total as f64) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::t;
    use crate::rating::track_key;
    use crate::tracks::TrackSortColumn;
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
            id: id.into(),
            title: title.into(),
            album: "Session".into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: dur,
            sample_rate: 96_000,
            bit_depth: 24,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![64; 8],
            cover_path: None,
            audio_path: PathBuf::from("demo.flac"),
        }
    }

    #[test]
    fn resolves_sorts_filters_and_ranks_candidates() {
        let tracks = vec![mk("1", "So What", "Miles", 240.0), mk("2", "Blue", "Bill", 180.0), mk("3", "Autumn", "Chet", 200.0)];
        let ids = vec!["1".into(), "2".into()];
        let lookup = |id: &str| tracks.iter().find(|t| t.id == id);
        let none = Ratings::new();

        let ids_of = |rows: Vec<(usize, &Track)>| rows.into_iter().map(|(slot, t)| format!("{slot}:{}", t.id)).collect::<Vec<_>>();
        let mut table = TracksViewState::playlist_page();

        // `#` is playlist order and a duplicate stays its own row (own slot).
        let dup_ids = vec!["1".into(), "2".into(), "1".into()];
        assert_eq!(ids_of(resolve_playlist_rows(&dup_ids, &table, &none, &Default::default(), lookup)), vec!["0:1", "1:2", "2:1"]);
        assert!(table.custom_order());

        table.sort_col = TrackSortColumn::Title;
        assert_eq!(ids_of(resolve_playlist_rows(&ids, &table, &none, &Default::default(), lookup)), vec!["1:2", "0:1"]);
        assert!(!table.custom_order());

        table.sort_col = TrackSortColumn::Index;
        table.artist_query = "miles".into();
        assert_eq!(ids_of(resolve_playlist_rows(&ids, &table, &none, &Default::default(), lookup)), vec!["0:1"]);
        assert!(!table.custom_order());

        table.artist_query.clear();
        table.sort_col = TrackSortColumn::Rating;
        let rated: Ratings = [(track_key("1"), 2), (track_key("3"), 5)].into_iter().collect();
        let ids3 = vec!["1".into(), "2".into(), "3".into()];
        assert_eq!(ids_of(resolve_playlist_rows(&ids3, &table, &rated, &Default::default(), lookup)), vec!["2:3", "0:1", "1:2"]);

        table.sort_col = TrackSortColumn::Plays;
        let plays: crate::tracks::PlayCounts = [("2".to_string(), 9), ("3".to_string(), 1)].into();
        assert_eq!(ids_of(resolve_playlist_rows(&ids3, &table, &none, &plays, lookup)), vec!["1:2", "2:3", "0:1"], "first click: most played first");
        table.toggle_sort(TrackSortColumn::Plays);
        assert_eq!(ids_of(resolve_playlist_rows(&ids3, &table, &none, &plays, lookup)), vec!["0:1", "2:3", "1:2"]);

        let cands = filter_add_candidates(&tracks, &ids, "", 8);
        assert_eq!(tracks[cands[0].0].id, "3");
        assert!(!cands[0].1);
        assert!(cands[1].1);
    }

    #[test]
    fn all_playlist_locale_keys_resolve_across_locales() {
        let keys = [
            "playlist.badge",
            "playlist.add_tracks",
            "playlist.add_placeholder",
            "playlist.add_btn",
            "playlist.added_btn",
            "playlist.done_adding",
            "playlist.rename",
            "playlist.rename_hint",
            "playlist.duplicate",
            "playlist.remove_dupes",
            "playlist.delete",
            "playlist.remove_track",
            "playlist.empty_title",
            "playlist.empty_desc",
            "playlist.empty_filtered",
            "playlist.no_candidates",
            "playlist.toast_renamed",
            "playlist.toast_duplicated",
            "playlist.toast_deleted",
            "playlist.toast_removed_track",
            "playlist.toast_no_dupes",
            "playlist.toast_deduped",
            "playlist.toast_queued_all",
        ];
        for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
            for key in keys {
                assert_ne!(t(loc, key), key, "missing locale key {key} for {loc:?}");
            }
        }
    }
}
