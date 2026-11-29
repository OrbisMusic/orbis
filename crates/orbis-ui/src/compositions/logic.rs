use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::is_hires_track;
use orbis_db::ClassicalGraphIndex;
use orbis_types::Track;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompositionCacheKey {
    tracks_rev: u64,
    tracks_len: usize,
    liked_rev: u64,
    classical_only: bool,
    focus_lossless: bool,
    focus_hires: bool,
    fav_only: bool,
    sort: CompositionSort,
    filter: String,
}

#[derive(Debug, Clone)]
pub struct CachedCompositionGroup {
    pub key: String,
    pub title: String,
    pub sort_key: String,
    pub composer: String,
    pub duration: f64,
    pub lead_idx: usize,
    /// Every track of the work, flat (play-all, liked filter).
    pub recording_indices: Vec<usize>,
    /// The same tracks split into performances: one per (album, artist).
    pub recordings: Vec<Recording>,
}

/// One performance of a work: its movements from one album by one performer.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub album: String,
    pub performer: String,
    pub track_indices: Vec<usize>,
    pub duration: f64,
}

/// Splits a work's tracks into recordings keyed by lowercase (album, artist), in first-seen order.
/// The performer shown is the tagged conductor/orchestra/soloist when there is one, else the track artist.
fn group_recordings(tracks: &[Track], list: &[usize], graph: &ClassicalGraphIndex) -> Vec<Recording> {
    let mut out: Vec<Recording> = Vec::new();
    let mut idx: HashMap<(String, String), usize> = HashMap::new();
    for &i in list {
        let t = &tracks[i];
        let k = (t.album.to_lowercase(), t.artist.to_lowercase());
        let at = *idx.entry(k).or_insert_with(|| {
            let performer = graph.performers_by_track.get(&t.id).filter(|v| !v.is_empty()).map_or_else(|| t.artist.clone(), |v| v.join(" · "));
            out.push(Recording { album: t.album.clone(), performer, track_indices: Vec::new(), duration: 0.0 });
            out.len() - 1
        });
        out[at].track_indices.push(i);
        out[at].duration += t.duration;
    }
    out
}

#[derive(Debug)]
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
    cache: RefCell<Option<(CompositionCacheKey, Rc<Vec<CachedCompositionGroup>>)>>,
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
            cache: RefCell::new(None),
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

    /// Returns cached grouped compositions in O(1) when inputs have not changed.
    pub fn grouped(
        &self,
        tracks: &[Track],
        liked: &[String],
        graph: &ClassicalGraphIndex,
        tracks_rev: u64,
        liked_rev: u64,
    ) -> Rc<Vec<CachedCompositionGroup>> {
        let key = CompositionCacheKey {
            tracks_rev,
            tracks_len: tracks.len(),
            liked_rev,
            classical_only: self.classical_only,
            focus_lossless: self.focus_lossless,
            focus_hires: self.focus_hires,
            fav_only: self.fav_only,
            sort: self.sort,
            filter: self.filter.clone(),
        };
        if let Some((ref cached_key, ref groups)) = *self.cache.borrow()
            && *cached_key == key
        {
            return Rc::clone(groups);
        }
        let computed = Rc::new(group_compositions(tracks, liked, graph, self));
        *self.cache.borrow_mut() = Some((key, Rc::clone(&computed)));
        computed
    }
}

/// Strips parenthetical edition/audio markers so multiple recordings cluster under one composition.
pub fn normalize_composition_title(raw: &str) -> String {
    let base = raw.split(['(', '[']).next().unwrap_or(raw).trim();
    let cleaned = base.trim_end_matches(['.', '-', ' ']).trim();
    if cleaned.is_empty() { raw.trim().to_string() } else { cleaned.to_string() }
}

pub fn group_compositions(
    tracks: &[Track],
    liked: &[String],
    graph: &ClassicalGraphIndex,
    st: &CompositionsViewState,
) -> Vec<CachedCompositionGroup> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let liked_set: HashSet<&str> = liked.iter().map(String::as_str).collect();
    let q = st.filter.trim().to_lowercase();

    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, String, Option<String>, Vec<usize>)> = Vec::new();

    for (ti, tr) in tracks.iter().enumerate() {
        if has_local && !tr.id.starts_with("local-") { continue; }
        let work_meta = graph.work_by_track.get(&tr.id);
        if st.classical_only && work_meta.is_none() && resolve_track_genre(tr) != "Classical" { continue; }
        if st.focus_lossless && tr.is_lossy { continue; }
        if st.focus_hires && !is_hires_track(tr) { continue; }
        let (key, title, work_composer) = if let Some((wid, wtitle, wcomp)) = work_meta {
            let comp = (!wcomp.is_empty()).then(|| wcomp.clone());
            (format!("work:{wid}"), wtitle.clone(), comp)
        } else {
            let title = normalize_composition_title(&tr.title);
            if title.is_empty() { continue; }
            (title.to_lowercase(), title, None)
        };
        if let Some(&idx) = idx_by_key.get(&key) {
            if groups[idx].2.is_none() && work_composer.is_some() { groups[idx].2 = work_composer; }
            groups[idx].3.push(ti);
        } else {
            idx_by_key.insert(key.clone(), groups.len());
            groups.push((key, title, work_composer, vec![ti]));
        }
    }

    let mut out: Vec<CachedCompositionGroup> = groups
        .into_iter()
        .filter_map(|(key, title, work_comp, list)| {
            if st.fav_only && !list.iter().any(|&i| liked_set.contains(tracks[i].id.as_str())) {
                return None;
            }
            let lead_idx = list.iter().copied().find(|&i| tracks[i].cover_path.is_some()).unwrap_or(list[0]);
            let lead = &tracks[lead_idx];
            let composer = work_comp
                .or_else(|| graph.composers_by_track.get(&lead.id).and_then(|v| v.first().cloned()))
                .unwrap_or_else(|| lead.artist.clone());
            let sort_key = title.to_lowercase();
            if !q.is_empty()
                && !sort_key.contains(&q)
                && !composer.to_lowercase().contains(&q)
                && !list.iter().any(|&i| tracks[i].artist.to_lowercase().contains(&q))
            {
                return None;
            }
            // Title-only groups are separate tracks, so each one is its own recording.
            let recordings = if key.starts_with("work:") {
                group_recordings(tracks, &list, graph)
            } else {
                list.iter().map(|&i| Recording { album: tracks[i].album.clone(), performer: tracks[i].artist.clone(), track_indices: vec![i], duration: tracks[i].duration }).collect()
            };
            let duration = recordings.first().map_or(lead.duration, |r| r.duration);
            Some(CachedCompositionGroup { key, title, sort_key, composer, duration, lead_idx, recording_indices: list, recordings })
        })
        .collect();

    match st.sort {
        CompositionSort::ByTitle => out.sort_by(|a, b| a.sort_key.cmp(&b.sort_key)),
        CompositionSort::ByPerformances => out.sort_by(|a, b| {
            b.recordings.len().cmp(&a.recordings.len()).then_with(|| a.sort_key.cmp(&b.sort_key))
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
            id: id.into(), title: title.into(), album: "Alb".into(), artist: artist.into(),
            genre: genre.into(), duration: 210.0, sample_rate: 48_000, bit_depth: 24,
            format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: vec![],
            cover_path: None, audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn clusters_sqlite_works_and_falls_back_to_normalized_titles() {
        assert_eq!(normalize_composition_title("Bond - Viva! (Official Audio)."), "Bond - Viva!");
        let tracks = vec![
            mk("local-1", "I. Allegro ma non troppo", "Berlin Philharmonic", "Classical"),
            mk("local-2", "II. Molto vivace", "Berlin Philharmonic", "Classical"),
            mk("local-3", "Four Seasons: Spring (Live)", "Vivaldi", "Classical"),
            mk("local-4", "Four Seasons: Spring (Remaster)", "Vivaldi", "Classical"),
        ];
        let mut graph = ClassicalGraphIndex::default();
        graph.work_by_track.insert("local-1".into(), ("w-9".into(), "Symphony No. 9".into(), "Ludwig van Beethoven".into()));
        graph.work_by_track.insert("local-2".into(), ("w-9".into(), "Symphony No. 9".into(), "Ludwig van Beethoven".into()));

        let st = CompositionsViewState::default();
        let cl = st.grouped(&tracks, &[], &graph, 1, 0);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[1].title, "Symphony No. 9");
        assert_eq!(cl[1].composer, "Ludwig van Beethoven");
        assert_eq!(cl[1].recording_indices.len(), 2);
        assert_eq!(cl[1].duration, 420.0);
        assert!(Rc::ptr_eq(&cl, &st.grouped(&tracks, &[], &graph, 1, 0)));
    }

    #[test]
    fn work_groups_tracks_into_recordings() {
        let mut tracks = Vec::new();
        let mut graph = ClassicalGraphIndex::default();
        for (n, (album, artist)) in [("A", "Karajan"); 4].into_iter().chain([("B", "Abbado"); 3]).enumerate() {
            let mut t = mk(&format!("local-{n}"), &format!("Mvt {n}"), artist, "Classical");
            t.album = album.into();
            graph.work_by_track.insert(t.id.clone(), ("w-5".into(), "Symphony No. 5".into(), "Beethoven".into()));
            if album == "B" { graph.performers_by_track.insert(t.id.clone(), vec!["Claudio Abbado".into(), "Wiener Philharmoniker".into()]); }
            tracks.push(t);
        }
        tracks.push(mk("local-x", "Solo piece", "Someone", "Classical"));
        let st = CompositionsViewState { sort: CompositionSort::ByPerformances, ..Default::default() };
        let cl = group_compositions(&tracks, &[], &graph, &st);
        let w = &cl[0];
        assert_eq!(w.title, "Symphony No. 5", "2 recordings sort before 1");
        assert_eq!(w.recordings.len(), 2);
        assert_eq!((w.recordings[0].album.as_str(), w.recordings[0].track_indices.len()), ("A", 4));
        assert_eq!(w.recordings[0].performer, "Karajan", "no credits: the track artist");
        assert_eq!(w.recordings[1].performer, "Claudio Abbado · Wiener Philharmoniker", "tagged conductor + orchestra");
        assert_eq!(w.duration, 4.0 * 210.0, "a work lasts one performance, not all of them");
        assert_eq!(cl[1].recordings.len(), 1);
    }
}
