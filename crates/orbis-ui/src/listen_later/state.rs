use crate::i18n::{t, tf};
use orbis_types::{ListenLaterItem, ListenLaterKind, LocaleId};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListenLaterFilterKind {
    #[default]
    All,
    Track,
    Album,
    Artist,
}

impl ListenLaterFilterKind {
    pub fn matches(self, kind: ListenLaterKind) -> bool {
        match self {
            Self::All => true,
            Self::Track => kind == ListenLaterKind::Track,
            Self::Album => kind == ListenLaterKind::Album,
            Self::Artist => kind == ListenLaterKind::Artist,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ListenLaterViewState {
    pub kind_filter: ListenLaterFilterKind,
    pub filter: String,
    pub filter_active: bool,
    pub header_menu_open: bool,
}

impl ListenLaterViewState {
    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.header_menu_open = false;
        self.filter_active = false;
    }
}

pub fn item_uid(kind: ListenLaterKind, key: &str) -> String {
    let prefix = match kind {
        ListenLaterKind::Track => "tr",
        ListenLaterKind::Album => "alb",
        ListenLaterKind::Artist => "art",
    };
    format!("{prefix}:{key}")
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn filter_listen_later<'a>(
    items: &'a [ListenLaterItem],
    kind_filter: ListenLaterFilterKind,
    query: &str,
) -> Vec<&'a ListenLaterItem> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .filter(|it| kind_filter.matches(it.kind))
        .filter(|it| {
            q.is_empty()
                || it.title.to_lowercase().contains(&q)
                || it.subtitle.to_lowercase().contains(&q)
        })
        .collect()
}

pub fn format_added_ago(added_at_unix: u64, now_unix: u64, locale: LocaleId) -> String {
    let diff = now_unix.saturating_sub(added_at_unix);
    if diff < 60 {
        t(locale, "history.just_now").into()
    } else if diff < 3_600 {
        let mins = diff / 60;
        if mins == 1 {
            t(locale, "history.one_min_ago").into()
        } else {
            let n = mins.to_string();
            tf(locale, "history.mins_ago", &[("n", &n)])
        }
    } else if diff < 86_400 {
        let hrs = diff / 3_600;
        if hrs == 1 {
            t(locale, "history.one_hour_ago").into()
        } else {
            let n = hrs.to_string();
            tf(locale, "history.hours_ago", &[("n", &n)])
        }
    } else {
        let days = diff / 86_400;
        if days == 1 {
            t(locale, "history.yesterday").into()
        } else {
            let n = days.to_string();
            tf(locale, "history.days_ago", &[("n", &n)])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(kind: ListenLaterKind, key: &str, title: &str, sub: &str, ts: u64) -> ListenLaterItem {
        ListenLaterItem {
            kind,
            key: key.into(),
            title: title.into(),
            subtitle: sub.into(),
            added_at_unix: ts,
        }
    }

    #[test]
    fn filters_by_kind_and_query_case_insensitively() {
        let items = vec![
            mk(
                ListenLaterKind::Track,
                "t1",
                "Kind of Blue",
                "Miles Davis",
                100,
            ),
            mk(ListenLaterKind::Album, "a1", "Nocturne", "Nils Frahm", 200),
            mk(
                ListenLaterKind::Artist,
                "miles davis",
                "Miles Davis",
                "Jazz",
                300,
            ),
        ];
        assert_eq!(
            filter_listen_later(&items, ListenLaterFilterKind::All, "").len(),
            3
        );
        assert_eq!(
            filter_listen_later(&items, ListenLaterFilterKind::Album, "").len(),
            1
        );
        assert_eq!(
            filter_listen_later(&items, ListenLaterFilterKind::All, "miles").len(),
            2
        );
        assert_eq!(
            filter_listen_later(&items, ListenLaterFilterKind::Track, "miles").len(),
            1
        );
    }

    #[test]
    fn formats_relative_added_timestamps() {
        assert_eq!(format_added_ago(1000, 1020, LocaleId::En), "Just now");
        assert_eq!(format_added_ago(1000, 1300, LocaleId::En), "5 minutes ago");
        assert_eq!(format_added_ago(1000, 11_800, LocaleId::En), "3 hours ago");
        assert_eq!(format_added_ago(1000, 173_800, LocaleId::En), "2 days ago");
        assert_ne!(format_added_ago(1000, 1020, LocaleId::Vi), "Just now");
        assert_ne!(format_added_ago(1000, 1020, LocaleId::Ja), "Just now");
    }
}
