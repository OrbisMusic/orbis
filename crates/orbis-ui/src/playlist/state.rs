use crate::tracks::TracksViewState;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{Playlist, format_clock};
use std::hash::{DefaultHasher, Hash, Hasher};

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

/// The open playlist's table as the catalog is asked for it: the table's column searches and sort, within the playlist
/// (`#` is its own order, a track in it twice is two rows).
pub fn playlist_query(table: &TracksViewState, key: &str) -> LibraryQuery {
    LibraryQuery { playlist: Some(key.to_string()), ..table.to_query() }
}

/// The whole playlist in its own order: what the hero adds up and Add-all queues.
pub fn playlist_all(key: &str) -> LibraryQuery {
    LibraryQuery { playlist: Some(key.to_string()), sort: QuerySort::Index, asc: true, ..LibraryQuery::default() }
}

/// Changes whenever a playlist's name or songs do: the writer's mirror (and so the open listing) is stale after that.
pub fn playlists_signature(playlists: &[Playlist]) -> u64 {
    let mut h = DefaultHasher::new();
    for p in playlists {
        (&p.key, &p.name, &p.songs).hash(&mut h);
    }
    h.finish()
}

pub fn format_playlist_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    if total >= 3600 { format!("{}h {:02}m", total / 3600, (total % 3600) / 60) } else { format_clock(total as f64) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::t;
    use orbis_types::LocaleId;

    #[test]
    fn drop_gap_maps_to_move_target() {
        assert_eq!(drop_target(2, 2), None);
        assert_eq!(drop_target(2, 3), None);
        assert_eq!(drop_target(2, 0), Some(0));
        assert_eq!(drop_target(0, 5), Some(4));
        assert_eq!(drop_target(3, 1), Some(1));
    }

    #[test]
    fn query_names_the_playlist_and_keeps_the_table_sort() {
        let mut table = TracksViewState::playlist_page();
        table.title_query = " Ng ".into();
        let q = playlist_query(&table, "pl-1");
        assert_eq!((q.playlist.as_deref(), q.sort, q.title_q.as_str()), (Some("pl-1"), QuerySort::Index, "ng"));
        assert_eq!(playlist_all("pl-1").title_q, "");
    }

    #[test]
    fn signature_follows_name_and_songs() {
        let mut pl = vec![Playlist { key: "a".into(), name: "A".into(), songs: vec!["1".into()], smart: None }];
        let before = playlists_signature(&pl);
        pl[0].songs.push("2".into());
        assert_ne!(playlists_signature(&pl), before);
        assert_eq!(format_playlist_duration(3_725.0), "1h 02m");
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
