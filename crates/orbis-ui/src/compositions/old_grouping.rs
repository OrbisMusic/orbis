//! The page's former in-memory grouping, kept as the oracle the SQL listing is compared against (`oracle_tests`).

use super::logic::{CompositionsViewState, Recording, RecordingSort, work_recordings};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::{fisher_yates_shuffle, is_hires_track};
use orbis_types::classical_view::{ClassicalQuery, ClassicalSort, album_without_disc, catalog_hit, catalog_norm, normalize_composition_title};
use orbis_types::{ClassicalGraphIndex, Track};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub(crate) struct CachedCompositionGroup {
    pub key: String,
    pub title: String,
    pub sort_key: String,
    pub composer: String,
    pub duration: f64,
    pub lead_idx: usize,
    /// Catalogue number from the work tags ("BWV 1007"); empty when untagged.
    pub catalog: String,
    /// Every track of the work, flat (play-all, liked filter).
    pub recording_indices: Vec<usize>,
    /// The same tracks split into performances: one per (album, artist).
    pub recordings: Vec<Recording>,
}

pub(crate) fn reference_recording<'a>(g: &'a CachedCompositionGroup, pinned: Option<&str>) -> Option<&'a Recording> {
    super::logic::reference_recording(&g.recordings, pinned)
}

/// Track indices to play a list of works: one recording each (the reference), movements together and
/// in order. `shuffle_seed` shuffles the works, never the movements.
pub(crate) fn work_queue(groups: &[CachedCompositionGroup], pinned: &std::collections::BTreeMap<String, String>, shuffle_seed: Option<u64>) -> Vec<usize> {
    let mut picks: Vec<&Recording> = groups.iter().filter_map(|g| reference_recording(g, pinned.get(&g.key).map(String::as_str))).collect();
    if let Some(seed) = shuffle_seed {
        fisher_yates_shuffle(&mut picks, seed);
    }
    picks.into_iter().flat_map(|r| r.track_indices.iter().copied()).collect()
}

pub(crate) fn group_compositions(
    tracks: &[Track],
    liked: &[String],
    liked_works: &[String],
    graph: &ClassicalGraphIndex,
    st: &ClassicalQuery,
) -> Vec<CachedCompositionGroup> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    let q = st.filter.trim().to_lowercase();
    let q_cat = catalog_norm(&q);

    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, String, Option<String>, Vec<usize>)> = Vec::new();

    for (ti, tr) in tracks.iter().enumerate() {
        if has_local && !tr.id.starts_with("local-") {
            continue;
        }
        let work_meta = graph.work_by_track.get(&tr.id);
        if st.classical_only && work_meta.is_none() && resolve_track_genre(tr) != "Classical" {
            continue;
        }
        if st.focus_lossless && tr.is_lossy {
            continue;
        }
        if st.focus_hires && !is_hires_track(tr) {
            continue;
        }
        let (key, title, work_composer) = if let Some((wid, wtitle, wcomp)) = work_meta {
            let comp = (!wcomp.is_empty()).then(|| wcomp.clone());
            (format!("work:{wid}"), wtitle.clone(), comp)
        } else {
            let title = normalize_composition_title(&tr.title);
            if title.is_empty() {
                continue;
            }
            (title.to_lowercase(), title, None)
        };
        if let Some(&idx) = idx_by_key.get(&key) {
            if groups[idx].2.is_none() && work_composer.is_some() {
                groups[idx].2 = work_composer;
            }
            groups[idx].3.push(ti);
        } else {
            idx_by_key.insert(key.clone(), groups.len());
            groups.push((key, title, work_composer, vec![ti]));
        }
    }

    let mut out: Vec<CachedCompositionGroup> = groups
        .into_iter()
        .filter_map(|(key, title, work_comp, list)| {
            if st.fav_only && !liked_works.contains(&key) && !list.iter().any(|&i| liked_set.contains(tracks[i].id.as_str())) {
                return None;
            }
            let lead_idx = list.iter().copied().find(|&i| tracks[i].cover_path.is_some()).unwrap_or(list[0]);
            let lead = &tracks[lead_idx];
            let composer = work_comp.or_else(|| graph.composers_by_track.get(&lead.id).and_then(|v| v.first().cloned())).unwrap_or_else(|| lead.artist.clone());
            let sort_key = title.to_lowercase();
            let catalog = key.strip_prefix("work:").and_then(|wid| graph.catalog_by_work.get(wid)).cloned().unwrap_or_default();
            // Catalogue search ignores spacing and dots ("bwv1007", "K550", "op 125"), in the tag or the title.
            let cat_hit = q_cat.len() >= 2
                && q_cat.chars().any(|c| c.is_ascii_digit())
                && (catalog_hit(&catalog_norm(&catalog), &q_cat) || catalog_hit(&catalog_norm(&title), &q_cat));
            if !q.is_empty()
                && !cat_hit
                && !sort_key.contains(&q)
                && !composer.to_lowercase().contains(&q)
                && !list.iter().any(|&i| crate::library_logic::contains_ci(&tracks[i].artist, &q))
            {
                return None;
            }
            let recordings = work_recordings(&key, tracks, &list, graph);
            let duration = recordings.first().map_or(lead.duration, |r| r.duration);
            Some(CachedCompositionGroup { key, title, sort_key, composer, duration, lead_idx, catalog, recording_indices: list, recordings })
        })
        .collect();

    match st.sort {
        ClassicalSort::ByName => out.sort_by(|a, b| a.sort_key.cmp(&b.sort_key)),
        ClassicalSort::ByCount => out.sort_by(|a, b| b.recordings.len().cmp(&a.recordings.len()).then_with(|| a.sort_key.cmp(&b.sort_key))),
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
