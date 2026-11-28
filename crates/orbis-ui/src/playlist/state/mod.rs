use orbis_types::{Track, format_clock};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistSort {
    #[default]
    Custom,
    Title,
    Artist,
    Duration,
}

impl PlaylistSort {
    pub fn next(self) -> Self {
        match self {
            Self::Custom => Self::Title,
            Self::Title => Self::Artist,
            Self::Artist => Self::Duration,
            Self::Duration => Self::Custom,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Custom => "playlist.sort_custom",
            Self::Title => "playlist.sort_title",
            Self::Artist => "playlist.sort_artist",
            Self::Duration => "playlist.sort_duration",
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

pub fn resolve_playlist_rows<'a>(
    song_ids: &[String],
    sort: PlaylistSort,
    query: &str,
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
        PlaylistSort::Title => rows.sort_by(|(ia, a), (ib, b)| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| ia.cmp(ib))
        }),
        PlaylistSort::Artist => rows.sort_by(|(ia, a), (ib, b)| {
            a.artist
                .to_lowercase()
                .cmp(&b.artist.to_lowercase())
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| ia.cmp(ib))
        }),
        PlaylistSort::Duration => rows
            .sort_by(|(ia, a), (ib, b)| a.duration.total_cmp(&b.duration).then_with(|| ia.cmp(ib))),
    }
    rows
}

pub fn filter_add_candidates<'a>(
    tracks: &'a [Track],
    existing: &[String],
    query: &str,
    limit: usize,
) -> Vec<(&'a Track, bool)> {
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
    let total = tracks
        .iter()
        .map(|t| t.duration.max(0.0))
        .sum::<f64>()
        .round() as u64;
    if total >= 3600 {
        format!("{}h {:02}m", total / 3600, (total % 3600) / 60)
    } else {
        format_clock(total as f64)
    }
}

#[cfg(test)]
mod tests;
