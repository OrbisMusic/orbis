use crate::genre_catalog::resolve_track_genre;
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompositionSort {
    #[default]
    ByTitle,
    ByPerformances,
}

impl CompositionSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByTitle => Self::ByPerformances,
            Self::ByPerformances => Self::ByTitle,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByTitle => "compositions.sort_title",
            Self::ByPerformances => "compositions.sort_performances",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompositionsViewState {
    pub classical_only: bool,
    pub focus_open: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub fav_only: bool,
    pub sort: CompositionSort,
    pub filter: String,
    pub filter_active: bool,
    pub expanded_key: Option<String>,
}

impl Default for CompositionsViewState {
    fn default() -> Self {
        Self {
            classical_only: true,
            focus_open: false,
            focus_lossless: false,
            focus_hires: false,
            fav_only: false,
            sort: CompositionSort::ByTitle,
            filter: String::new(),
            filter_active: false,
            expanded_key: None,
        }
    }
}

impl CompositionsViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }
}

pub struct CompositionGroup<'a> {
    pub key: String,
    pub title: String,
    pub composer: String,
    pub duration: f64,
    pub lead: &'a Track,
    pub recordings: Vec<&'a Track>,
}

/// Strips parenthetical edition/audio markers so multiple recordings cluster under one composition.
pub fn normalize_composition_title(raw: &str) -> String {
    let base = raw.split(['(', '[']).next().unwrap_or(raw).trim();
    let cleaned = base.trim_end_matches(['.', '-', ' ']).trim();
    if cleaned.is_empty() { raw.trim().to_string() } else { cleaned.to_string() }
}

fn is_hires(t: &Track) -> bool {
    t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000
}

pub fn group_compositions<'a>(
    tracks: &'a [Track],
    liked: &[String],
    st: &CompositionsViewState,
) -> Vec<CompositionGroup<'a>> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    let q = st.filter.trim().to_lowercase();

    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, String, Vec<&'a Track>)> = Vec::new();

    for tr in tracks {
        if has_local && !tr.id.starts_with("local-") {
            continue;
        }
        if st.classical_only && resolve_track_genre(tr) != "Classical" {
            continue;
        }
        if st.focus_lossless && tr.is_lossy {
            continue;
        }
        if st.focus_hires && !is_hires(tr) {
            continue;
        }
        let title = normalize_composition_title(&tr.title);
        if title.is_empty() {
            continue;
        }
        let key = title.to_lowercase();
        if let Some(&idx) = idx_by_key.get(&key) {
            groups[idx].2.push(tr);
        } else {
            idx_by_key.insert(key.clone(), groups.len());
            groups.push((key, title, vec![tr]));
        }
    }

    let mut out: Vec<CompositionGroup<'a>> = groups
        .into_iter()
        .filter(|(_, title, list)| {
            (!st.fav_only || list.iter().any(|t| liked_set.contains(t.id.as_str())))
                && (q.is_empty()
                    || title.to_lowercase().contains(&q)
                    || list.iter().any(|t| t.artist.to_lowercase().contains(&q)))
        })
        .map(|(key, title, list)| {
            let lead = list.iter().copied().find(|t| t.cover_path.is_some()).unwrap_or(list[0]);
            let composer = lead.artist.clone();
            let duration = lead.duration;
            CompositionGroup { key, title, composer, duration, lead, recordings: list }
        })
        .collect();

    match st.sort {
        CompositionSort::ByTitle => out.sort_by_key(|g| g.title.to_lowercase()),
        CompositionSort::ByPerformances => out.sort_by(|a, b| {
            b.recordings.len().cmp(&a.recordings.len()).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        }),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(id: &str, title: &str, artist: &str, genre: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "Alb".into(),
            artist: artist.into(),
            genre: genre.into(),
            duration: 210.0,
            sample_rate: 48_000,
            bit_depth: 24,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn clusters_multiple_recordings_of_same_composition() {
        assert_eq!(normalize_composition_title("Bond - Viva! (Official Audio)."), "Bond - Viva!");
        let tracks = vec![
            mk("local-1", "Four Seasons: Spring (Live)", "Vivaldi", "Classical"),
            mk("local-2", "Four Seasons: Spring (Remaster)", "Vivaldi", "Classical"),
            mk("local-3", "Midnight Groove", "DJ", "Electronic"),
        ];
        let mut st = CompositionsViewState::default();
        let cl = group_compositions(&tracks, &[], &st);
        assert_eq!(cl.len(), 1);
        assert_eq!(cl[0].recordings.len(), 2);

        st.classical_only = false;
        assert_eq!(group_compositions(&tracks, &[], &st).len(), 2);
    }
}
