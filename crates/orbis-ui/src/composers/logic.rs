use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::is_hires_track;
use orbis_types::ClassicalGraphIndex;
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

/// Two-way sort shared by Composers (name / track count) and Compositions (title / performances).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClassicalSort {
    #[default]
    ByName,
    ByCount,
}

impl ClassicalSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByName => Self::ByCount,
            Self::ByCount => Self::ByName,
        }
    }
}

pub fn sort_label_key(sort: ClassicalSort) -> &'static str {
    match sort {
        ClassicalSort::ByName => "composers.sort_name",
        ClassicalSort::ByCount => "composers.sort_tracks",
    }
}

/// What decides which groups a page shows; the page asks for a new grouping whenever it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassicalFilter {
    pub classical_only: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub fav_only: bool,
    pub sort: ClassicalSort,
    pub filter: String,
}

#[derive(Debug, Clone)]
pub struct CachedComposerGroup {
    pub name: String,
    pub sort_key: String,
    pub album_count: usize,
    /// Indices into the page's `ClassicalSnapshot::tracks`.
    pub lead_idx: usize,
    pub track_indices: Vec<usize>,
}

/// A Composers or Compositions grid entry, built from the shared filter state.
pub trait ClassicalGroup: Sized {
    /// `liked_works`: work keys the user favourited (Compositions only; Composers ignores it).
    fn build(tracks: &[Track], liked: &[String], liked_works: &[String], graph: &ClassicalGraphIndex, st: &ClassicalFilter) -> Vec<Self>;
}

impl ClassicalGroup for CachedComposerGroup {
    fn build(tracks: &[Track], liked: &[String], _liked_works: &[String], graph: &ClassicalGraphIndex, st: &ClassicalFilter) -> Vec<Self> {
        group_composers(tracks, liked, graph, st)
    }
}

/// Filter/sort state shared by the Composers and Compositions pages (the groups live in `LibraryPages`).
#[derive(Debug)]
pub struct ClassicalViewState {
    pub classical_only: bool,
    pub focus_open: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub fav_only: bool,
    pub sort: ClassicalSort,
    pub filter: String,
    pub filter_active: bool,
    /// Composers: the open composer. Compositions: the expanded work key.
    pub selected: Option<String>,
    /// Compositions only: order of the recordings inside an expanded work.
    pub recording_sort: crate::compositions::logic::RecordingSort,
    /// Windows of the page's rows: Compositions' work rows before and after the expanded one; Composers' grid uses the first.
    pub row_windows: [crate::tracks::page_rows::RowWindow; 2],
}

pub type ComposersViewState = ClassicalViewState;

impl Default for ClassicalViewState {
    fn default() -> Self {
        Self {
            classical_only: true,
            focus_open: false,
            focus_lossless: false,
            focus_hires: false,
            fav_only: false,
            sort: ClassicalSort::ByName,
            filter: String::new(),
            filter_active: false,
            selected: None,
            recording_sort: Default::default(),
            row_windows: Default::default(),
        }
    }
}

impl ClassicalViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
    }

    pub fn spec(&self) -> ClassicalFilter {
        ClassicalFilter {
            classical_only: self.classical_only,
            focus_lossless: self.focus_lossless,
            focus_hires: self.focus_hires,
            fav_only: self.fav_only,
            sort: self.sort,
            filter: self.filter.clone(),
        }
    }
}

fn clean_composer_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_lowercase();
    if matches!(low.as_str(), "unknown" | "unknown artist" | "various" | "various artists" | "music") {
        return None;
    }
    Some(trimmed.to_string())
}

fn resolve_track_composers(tr: &Track, graph: &ClassicalGraphIndex) -> Vec<String> {
    if let Some(real) = graph.composers_by_track.get(&tr.id)
        && !real.is_empty()
    {
        return real.clone();
    }
    if let Some((_, _, work_comp)) = graph.work_by_track.get(&tr.id)
        && let Some(c) = clean_composer_name(work_comp)
    {
        return vec![c];
    }
    clean_composer_name(&tr.artist).into_iter().collect()
}

pub fn group_composers(tracks: &[Track], liked: &[String], graph: &ClassicalGraphIndex, st: &ClassicalFilter) -> Vec<CachedComposerGroup> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    let q = st.filter.trim().to_lowercase();

    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, String, HashSet<String>, Vec<usize>)> = Vec::new();

    for (ti, tr) in tracks.iter().enumerate() {
        if has_local && !tr.id.starts_with("local-") {
            continue;
        }
        let has_work = graph.work_by_track.contains_key(&tr.id);
        if st.classical_only && !has_work && resolve_track_genre(tr) != "Classical" {
            continue;
        }
        if st.focus_lossless && tr.is_lossy {
            continue;
        }
        if st.focus_hires && !is_hires_track(tr) {
            continue;
        }
        let alb = tr.cluster_key();
        for name in resolve_track_composers(tr, graph) {
            let key = name.to_lowercase();
            if let Some(&idx) = idx_by_key.get(&key) {
                groups[idx].2.insert(alb.clone());
                groups[idx].3.push(ti);
            } else {
                idx_by_key.insert(key.clone(), groups.len());
                let mut albs = HashSet::new();
                albs.insert(alb.clone());
                groups.push((name, key, albs, vec![ti]));
            }
        }
    }

    let mut out: Vec<CachedComposerGroup> = groups
        .into_iter()
        .filter(|(_, sort_key, _, list)| {
            (!st.fav_only || list.iter().any(|&i| liked_set.contains(tracks[i].id.as_str()))) && (q.is_empty() || sort_key.contains(&q))
        })
        .map(|(name, sort_key, albs, list)| {
            let lead_idx = list.iter().copied().find(|&i| tracks[i].cover_path.is_some()).unwrap_or(list[0]);
            CachedComposerGroup { name, sort_key, album_count: albs.len(), lead_idx, track_indices: list }
        })
        .collect();

    match st.sort {
        ClassicalSort::ByName => out.sort_by(|a, b| a.sort_key.cmp(&b.sort_key)),
        ClassicalSort::ByCount => out.sort_by(|a, b| b.track_indices.len().cmp(&a.track_indices.len()).then_with(|| a.sort_key.cmp(&b.sort_key))),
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
    fn prefers_real_sqlite_composer_credit_over_performer_artist() {
        let tracks = vec![
            mk("local-1", "Symphony No. 9", "Berlin Philharmonic", "Classical"),
            mk("local-2", "Nocturne", "Frederic Chopin", "Classical"),
            mk("local-3", "So What", "Miles Davis", "Jazz"),
        ];
        let mut graph = ClassicalGraphIndex::default();
        graph.composers_by_track.insert("local-1".into(), vec!["Ludwig van Beethoven".into()]);

        let mut st = ComposersViewState::default();
        let classical = group_composers(&tracks, &[], &graph, &st.spec());
        assert_eq!(classical.len(), 2);
        assert_eq!(classical[0].name, "Frederic Chopin");
        assert_eq!(classical[1].name, "Ludwig van Beethoven");

        st.classical_only = false;
        assert_eq!(group_composers(&tracks, &[], &graph, &st.spec()).len(), 3);
    }
}
