use crate::genre_catalog::resolve_track_genre;
use orbis_types::Track;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackSortColumn {
    Index,
    Title,
    Duration,
    #[default]
    Artist,
    Album,
    Format,
    Genre,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFilterColumn {
    Title,
    Artist,
    Album,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TracksPopover {
    PlayMenu,
    Columns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackColumnVisibility {
    pub index: bool,
    pub length: bool,
    pub artist: bool,
    pub album: bool,
    pub format: bool,
    pub genre: bool,
}

impl Default for TrackColumnVisibility {
    fn default() -> Self {
        Self {
            index: true,
            length: true,
            artist: true,
            album: true,
            format: true,
            genre: false,
        }
    }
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
}

impl Default for TracksViewState {
    fn default() -> Self {
        Self {
            sort_col: TrackSortColumn::Artist,
            sort_asc: true,
            focus_open: false,
            favorites_only: false,
            focus_format: None,
            focus_genre: None,
            title_query: String::new(),
            artist_query: String::new(),
            album_query: String::new(),
            active_search: None,
            popover: None,
            columns: TrackColumnVisibility::default(),
        }
    }
}

impl TracksViewState {
    pub fn toggle_sort(&mut self, col: TrackSortColumn) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = true;
        }
    }

    pub fn close_popovers(&mut self) {
        self.popover = None;
    }

    pub fn toggle_popover(&mut self, kind: TracksPopover) {
        self.popover = if self.popover == Some(kind) { None } else { Some(kind) };
    }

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
        self.favorites_only
            || self.focus_format.is_some()
            || self.focus_genre.is_some()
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

    pub fn filter_and_sort<'a>(&self, tracks: &'a [Track], liked: &[String]) -> Vec<(usize, &'a Track)> {
        let tq = self.title_query.trim().to_lowercase();
        let aq = self.artist_query.trim().to_lowercase();
        let alq = self.album_query.trim().to_lowercase();

        let mut rows: Vec<(usize, &'a Track)> = tracks
            .iter()
            .enumerate()
            .filter(|(_, tr)| {
                if self.favorites_only && !liked.iter().any(|id| id == &tr.id) {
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
                if let Some(gen) = self.focus_genre.as_deref()
                    && !resolve_track_genre(tr).eq_ignore_ascii_case(gen)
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
            .collect();

        rows.sort_by(|(idx_a, a), (idx_b, b)| {
            let ord = match self.sort_col {
                TrackSortColumn::Index => idx_a.cmp(idx_b),
                TrackSortColumn::Title => cmp_ci(&a.title, &b.title),
                TrackSortColumn::Duration => a.duration.total_cmp(&b.duration),
                TrackSortColumn::Artist => {
                    cmp_ci(&a.artist, &b.artist)
                        .then_with(|| cmp_ci(&a.album, &b.album))
                        .then_with(|| cmp_ci(&a.title, &b.title))
                }
                TrackSortColumn::Album => {
                    cmp_ci(&a.album, &b.album).then_with(|| cmp_ci(&a.title, &b.title))
                }
                TrackSortColumn::Format => a
                    .format
                    .to_lowercase()
                    .cmp(&b.format.to_lowercase())
                    .then_with(|| b.sample_rate.cmp(&a.sample_rate))
                    .then_with(|| b.bit_depth.cmp(&a.bit_depth)),
                TrackSortColumn::Genre => {
                    cmp_ci(&resolve_track_genre(a), &resolve_track_genre(b))
                        .then_with(|| cmp_ci(&a.title, &b.title))
                }
            };
            let ordered = if self.sort_asc { ord } else { ord.reverse() };
            ordered.then_with(|| idx_a.cmp(idx_b))
        });
        rows
    }
}

fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

pub fn format_spec_label(t: &Track) -> (String, String) {
    if t.is_dsd {
        let rate_mhz = f64::from(t.sample_rate) / 1_000_000.0;
        return (t.format.to_uppercase(), format!("{rate_mhz:.1} MHz"));
    }
    let khz = f64::from(t.sample_rate) / 1000.0;
    let khz_str = if (khz.fract()).abs() < 0.05 {
        format!("{khz:.0}k")
    } else {
        format!("{khz:.1}k")
    };
    let detail = if t.is_lossy {
        khz_str
    } else {
        format!("{}/{khz_str}", t.bit_depth)
    };
    (t.format.to_uppercase(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(id: &str, title: &str, artist: &str, album: &str, dur: f64, fmt: &str, lossy: bool) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: album.into(),
            artist: artist.into(),
            genre: "Electronic".into(),
            duration: dur,
            sample_rate: if lossy { 44_100 } else { 96_000 },
            bit_depth: if lossy { 16 } else { 24 },
            format: fmt.into(),
            is_lossy: lossy,
            is_dsd: false,
            wave: vec![64; 8],
            cover_path: None,
            audio_path: PathBuf::from("demo.flac"),
        }
    }

    #[test]
    fn filters_and_sorts_tracks_accurately() {
        let tracks = vec![
            mk("1", "Victory", "Bond Quartet", "Unknown Album", 215.0, "FLAC", false),
            mk("2", "Fire", "Elektronomia", "Fire Single", 190.0, "MP3", true),
            mk("3", "Violin Celebration", "Elephant Parade", "Opening", 210.0, "FLAC", false),
        ];
        let liked = vec!["1".into(), "3".into()];
        let mut st = TracksViewState::default();

        let all = st.filter_and_sort(&tracks, &liked);
        assert_eq!(all.iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["1", "2", "3"]);

        st.favorites_only = true;
        st.focus_format = Some("hires".into());
        st.toggle_sort(TrackSortColumn::Duration);
        let filtered = st.filter_and_sort(&tracks, &liked);
        assert_eq!(filtered.iter().map(|(_, t)| t.id.as_str()).collect::<Vec<_>>(), vec!["3", "1"]);

        st.title_query = "vic".into();
        let narrowed = st.filter_and_sort(&tracks, &liked);
        assert_eq!(narrowed.len(), 1);
        assert_eq!(narrowed[0].1.id, "1");
    }
}
