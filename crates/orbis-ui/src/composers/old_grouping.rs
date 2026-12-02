//! The page's former in-memory grouping, kept as the oracle the SQL listing is compared against (`oracle_tests`).

use super::logic::resolve_track_composers;
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::is_hires_track;
use orbis_types::classical_view::{ClassicalQuery, ClassicalSort};
use orbis_types::{ClassicalGraphIndex, Track};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub(crate) struct CachedComposerGroup {
    pub name: String,
    pub sort_key: String,
    pub album_count: usize,
    pub lead_idx: usize,
    pub track_indices: Vec<usize>,
}

pub(crate) fn group_composers(tracks: &[Track], liked: &[String], graph: &ClassicalGraphIndex, st: &ClassicalQuery) -> Vec<CachedComposerGroup> {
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
    use crate::composers::logic::ComposersViewState;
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
        let classical = group_composers(&tracks, &[], &graph, &st.query());
        assert_eq!(classical.len(), 2);
        assert_eq!(classical[0].name, "Frederic Chopin");
        assert_eq!(classical[1].name, "Ludwig van Beethoven");

        st.classical_only = false;
        assert_eq!(group_composers(&tracks, &[], &graph, &st.query()).len(), 3);
    }
}
