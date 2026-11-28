use crate::i18n::{t, tf};
use orbis_types::{LocaleId, PlayHistoryEntry, Track};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_HISTORY_ENTRIES: usize = 500;

#[derive(Debug, Clone)]
pub struct HistoryViewState {
    pub filter: String,
    pub filter_active: bool,
    pub header_menu_open: bool,
    pub row_menu_id: Option<u64>,
    pub active_entry_id: Option<u64>,
    pub active_track_id: Option<String>,
    pub next_id: u64,
}

impl Default for HistoryViewState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            filter_active: false,
            header_menu_open: false,
            row_menu_id: None,
            active_entry_id: None,
            active_track_id: None,
            next_id: 1,
        }
    }
}

impl HistoryViewState {
    pub fn from_existing(entries: &[PlayHistoryEntry]) -> Self {
        let max_id = entries.iter().map(|e| e.id).max().unwrap_or(0);
        Self {
            next_id: max_id.saturating_add(1),
            ..Self::default()
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open || self.row_menu_id.is_some()
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
        self.row_menu_id = None;
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn calc_played_pct(elapsed: f64, duration: f64) -> u8 {
    if !elapsed.is_finite() || !duration.is_finite() || duration <= 0.1 {
        return 0;
    }
    ((elapsed / duration) * 100.0).round().clamp(0.0, 100.0) as u8
}

pub fn format_played_ago(played_at_unix: u64, now_unix: u64, loc: LocaleId) -> String {
    let diff = now_unix.saturating_sub(played_at_unix);
    if diff < 45 {
        t(loc, "history.just_now").to_string()
    } else if diff < 90 {
        t(loc, "history.one_min_ago").to_string()
    } else if diff < 3600 {
        let n = (diff / 60).to_string();
        tf(loc, "history.mins_ago", &[("n", &n)])
    } else if diff < 7200 {
        t(loc, "history.one_hour_ago").to_string()
    } else if diff < 86_400 {
        let n = (diff / 3600).to_string();
        tf(loc, "history.hours_ago", &[("n", &n)])
    } else if diff < 172_800 {
        t(loc, "history.yesterday").to_string()
    } else {
        let n = (diff / 86_400).to_string();
        tf(loc, "history.days_ago", &[("n", &n)])
    }
}

pub fn filter_history<'a>(
    entries: &'a [PlayHistoryEntry],
    query: &str,
    lookup: impl Fn(&str) -> Option<&'a Track>,
) -> Vec<&'a PlayHistoryEntry> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            let Some(tr) = lookup(&entry.track_id) else {
                return false;
            };
            if q.is_empty() {
                return true;
            }
            tr.title.to_lowercase().contains(&q)
                || tr.artist.to_lowercase().contains(&q)
                || tr.album.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk_track(id: &str, title: &str, artist: &str, album: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: album.into(),
            artist: artist.into(),
            genre: "Classical".into(),
            duration: 210.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![64; 8],
            cover_path: None,
            audio_path: PathBuf::from("demo.flac"),
        }
    }

    #[test]
    fn formats_relative_play_times_and_pct() {
        let now = 1_700_000_000;
        assert_eq!(format_played_ago(now - 10, now, LocaleId::En), "Just now");
        assert_eq!(
            format_played_ago(now - 60, now, LocaleId::En),
            "1 minute ago"
        );
        assert_eq!(
            format_played_ago(now - 45 * 60, now, LocaleId::En),
            "45 minutes ago"
        );
        assert_eq!(
            format_played_ago(now - 3600, now, LocaleId::En),
            "1 hour ago"
        );
        assert_eq!(
            format_played_ago(now - 5 * 3600, now, LocaleId::En),
            "5 hours ago"
        );
        assert_eq!(
            format_played_ago(now - 90_000, now, LocaleId::En),
            "Yesterday"
        );
        assert_eq!(
            format_played_ago(now - 3 * 86_400, now, LocaleId::En),
            "3 days ago"
        );
        assert_eq!(calc_played_pct(126.0, 210.0), 60);
        assert_eq!(calc_played_pct(250.0, 210.0), 100);
    }

    #[test]
    fn filters_history_by_track_artist_and_album() {
        let t1 = mk_track(
            "1",
            "Grand Opening: Violin Celebration",
            "Elephant Parade",
            "Unknown Album",
        );
        let t2 = mk_track("2", "Victory", "Bond Quartet", "Classical Hits");
        let entries = vec![
            PlayHistoryEntry {
                id: 2,
                track_id: "2".into(),
                played_at_unix: 200,
                played_pct: 100,
                duration: 215.0,
            },
            PlayHistoryEntry {
                id: 1,
                track_id: "1".into(),
                played_at_unix: 100,
                played_pct: 60,
                duration: 210.0,
            },
        ];
        let lookup = |id: &str| match id {
            "1" => Some(&t1),
            "2" => Some(&t2),
            _ => None,
        };
        assert_eq!(filter_history(&entries, "", lookup).len(), 2);
        assert_eq!(filter_history(&entries, "elephant", lookup)[0].id, 1);
        assert_eq!(filter_history(&entries, "hits", lookup)[0].id, 2);
    }

    #[test]
    fn all_history_locale_keys_resolve_across_locales() {
        let keys = [
            "nav.history",
            "history.title",
            "history.one_play",
            "history.many_plays",
            "history.filtered_plays",
            "history.col_played",
            "history.col_track",
            "history.col_artist",
            "history.col_album",
            "history.playing_now",
            "history.just_now",
            "history.one_min_ago",
            "history.mins_ago",
            "history.one_hour_ago",
            "history.hours_ago",
            "history.yesterday",
            "history.days_ago",
            "history.filter_placeholder",
            "history.play_recent",
            "history.shuffle_history",
            "history.save_playlist",
            "history.clear_all",
            "history.remove_entry",
            "history.empty_title",
            "history.empty_desc",
            "history.empty_filtered",
            "history.toast_removed",
            "history.toast_cleared",
            "history.toast_saved_playlist",
        ];
        for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
            for key in keys {
                assert_ne!(t(loc, key), key, "missing locale key {key} for {loc:?}");
            }
        }
    }
}
