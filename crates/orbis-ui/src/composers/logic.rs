use crate::genre_catalog::resolve_track_genre;
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComposerSort {
    #[default]
    ByName,
    ByTracks,
}

impl ComposerSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByName => Self::ByTracks,
            Self::ByTracks => Self::ByName,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByName => "composers.sort_name",
            Self::ByTracks => "composers.sort_tracks",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ComposersViewState {
    pub classical_only: bool,
    pub focus_open: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub fav_only: bool,
    pub sort: ComposerSort,
    pub filter: String,
    pub filter_active: bool,
    pub selected: Option<String>,
}

impl Default for ComposersViewState {
    fn default() -> Self {
        Self {
            classical_only: true,
            focus_open: false,
            focus_lossless: false,
            focus_hires: false,
            fav_only: false,
            sort: ComposerSort::ByName,
            filter: String::new(),
            filter_active: false,
            selected: None,
        }
    }
}

impl ComposersViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }
}

pub struct ComposerGroup<'a> {
    pub name: String,
    pub album_count: usize,
    pub lead: &'a Track,
    pub tracks: Vec<&'a Track>,
}

fn is_hires(t: &Track) -> bool {
    t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000
}

fn clean_composer_name(artist: &str) -> Option<String> {
    let trimmed = artist.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_lowercase();
    if matches!(low.as_str(), "unknown" | "unknown artist" | "various" | "various artists" | "music") {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn group_composers<'a>(
    tracks: &'a [Track],
    liked: &[String],
    st: &ComposersViewState,
) -> Vec<ComposerGroup<'a>> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    let q = st.filter.trim().to_lowercase();

    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, HashSet<String>, Vec<&'a Track>)> = Vec::new();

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
        let Some(name) = clean_composer_name(&tr.artist) else { continue };
        let key = name.to_lowercase();
        let alb = tr.cluster_key();
        if let Some(&idx) = idx_by_key.get(&key) {
            groups[idx].1.insert(alb);
            groups[idx].2.push(tr);
        } else {
            idx_by_key.insert(key, groups.len());
            let mut albs = HashSet::new();
            albs.insert(alb);
            groups.push((name, albs, vec![tr]));
        }
    }

    let mut out: Vec<ComposerGroup<'a>> = groups
        .into_iter()
        .filter(|(name, _, list)| {
            (!st.fav_only || list.iter().any(|t| liked_set.contains(t.id.as_str())))
                && (q.is_empty() || name.to_lowercase().contains(&q))
        })
        .map(|(name, albs, list)| {
            let lead = list.iter().copied().find(|t| t.cover_path.is_some()).unwrap_or(list[0]);
            ComposerGroup { name, album_count: albs.len(), lead, tracks: list }
        })
        .collect();

    match st.sort {
        ComposerSort::ByName => out.sort_by_key(|g| g.name.to_lowercase()),
        ComposerSort::ByTracks => out.sort_by(|a, b| {
            b.tracks.len().cmp(&a.tracks.len()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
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
            duration: 200.0,
            sample_rate: 96_000,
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
    fn groups_classical_and_all_composers_cleanly() {
        let tracks = vec![
            mk("local-1", "Violin Concerto", "Antonio Vivaldi", "Classical"),
            mk("local-2", "Nocturne", "Frederic Chopin", "Classical"),
            mk("local-3", "So What", "Miles Davis", "Jazz"),
        ];
        let mut st = ComposersViewState::default();
        let classical = group_composers(&tracks, &[], &st);
        assert_eq!(classical.len(), 2);
        assert_eq!(classical[0].name, "Antonio Vivaldi");

        st.classical_only = false;
        assert_eq!(group_composers(&tracks, &[], &st).len(), 3);
        st.filter = "miles".into();
        assert_eq!(group_composers(&tracks, &[], &st).len(), 1);
    }
}
