use crate::composers::logic::{ClassicalGroup, ClassicalSort, ClassicalViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::is_hires_track;
use orbis_db::ClassicalGraphIndex;
use orbis_types::Track;
use std::collections::{HashMap, HashSet};

pub fn sort_label_key(sort: ClassicalSort) -> &'static str {
    match sort {
        ClassicalSort::ByName => "compositions.sort_title",
        ClassicalSort::ByCount => "compositions.sort_performances",
    }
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
    /// Earliest tagged year among its movements.
    pub year: Option<u16>,
}

/// Order of the recordings listed under one work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordingSort {
    /// Library order (first seen).
    #[default]
    Library,
    /// Conductor first when credited, else the performer.
    Performer,
    /// Oldest first; untagged years last.
    Year,
    /// Shortest first.
    Duration,
}

impl RecordingSort {
    pub fn next(self) -> Self {
        match self {
            Self::Library => Self::Performer,
            Self::Performer => Self::Year,
            Self::Year => Self::Duration,
            Self::Duration => Self::Library,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Library => "compositions.rec_sort_library",
            Self::Performer => "compositions.rec_sort_performer",
            Self::Year => "compositions.rec_sort_year",
            Self::Duration => "compositions.rec_sort_duration",
        }
    }

    /// The recordings in this order; ties keep library order.
    pub fn apply(self, recs: &[Recording]) -> Vec<&Recording> {
        let mut out: Vec<&Recording> = recs.iter().collect();
        match self {
            Self::Library => {}
            Self::Performer => out.sort_by_cached_key(|r| r.performer.to_lowercase()),
            Self::Year => out.sort_by_key(|r| r.year.unwrap_or(u16::MAX)),
            Self::Duration => out.sort_by(|a, b| a.duration.total_cmp(&b.duration)),
        }
        out
    }
}

/// "CD 2", "disc12", "Disk 3": a box set's disc marker and nothing else.
fn is_disc_marker(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    ["cd", "disc", "disk"].iter().any(|m| l.strip_prefix(m).map(str::trim).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
}

/// Album name without a trailing box set disc marker ("Complete Symphonies - CD 3", "The Ring (Disc 4)"),
/// so a performance spread over discs stays one recording. Other brackets like "(1963)" are kept: they
/// can tell two cycles by the same artist apart.
fn album_without_disc(album: &str) -> &str {
    const SEP: [char; 6] = [' ', ',', '-', ':', '/', '–'];
    let trimmed = album.trim_end();
    if trimmed.ends_with([')', ']']) && let Some(open) = trimmed.rfind(['(', '['])
        && is_disc_marker(&trimmed[open + 1..trimmed.len() - 1])
    {
        let head = trimmed[..open].trim_end();
        if !head.is_empty() { return head; }
    }
    // ASCII lowering keeps byte offsets valid for slicing `trimmed`.
    let lower = trimmed.to_ascii_lowercase();
    for marker in ["cd", "disc", "disk"] {
        if let Some(at) = lower.rfind(marker) && at > 0 && trimmed[..at].ends_with(SEP) && is_disc_marker(&trimmed[at..]) {
            let head = trimmed[..at].trim_end_matches(SEP);
            if !head.is_empty() { return head; }
        }
    }
    trimmed
}

/// Splits a work's tracks into recordings keyed by lowercase (album without disc marker, artist), in first-seen order.
/// The performer shown is the tagged conductor/orchestra/soloist when there is one, else the track artist.
fn group_recordings(tracks: &[Track], list: &[usize], graph: &ClassicalGraphIndex) -> Vec<Recording> {
    let mut out: Vec<Recording> = Vec::new();
    let mut idx: HashMap<(String, String), usize> = HashMap::new();
    for &i in list {
        let t = &tracks[i];
        let album = album_without_disc(&t.album);
        let k = (album.to_lowercase(), t.artist.to_lowercase());
        let at = *idx.entry(k).or_insert_with(|| {
            let performer = graph.performers_by_track.get(&t.id).filter(|v| !v.is_empty()).map_or_else(|| t.artist.clone(), |v| v.join(" · "));
            out.push(Recording { album: album.to_string(), performer, track_indices: Vec::new(), duration: 0.0, year: None });
            out.len() - 1
        });
        let rec = &mut out[at];
        rec.track_indices.push(i);
        rec.duration += t.duration;
        if let Some(&y) = graph.year_by_track.get(&t.id) { rec.year = Some(rec.year.map_or(y, |old| old.min(y))); }
    }
    out
}

pub type CompositionsViewState = ClassicalViewState<CachedCompositionGroup>;

impl ClassicalGroup for CachedCompositionGroup {
    fn build(tracks: &[Track], liked: &[String], graph: &ClassicalGraphIndex, st: &ClassicalViewState<Self>) -> Vec<Self> {
        group_compositions(tracks, liked, graph, st)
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
                list.iter().map(|&i| Recording { album: tracks[i].album.clone(), performer: tracks[i].artist.clone(), track_indices: vec![i], duration: tracks[i].duration, year: None }).collect()
            };
            let duration = recordings.first().map_or(lead.duration, |r| r.duration);
            Some(CachedCompositionGroup { key, title, sort_key, composer, duration, lead_idx, recording_indices: list, recordings })
        })
        .collect();

    match st.sort {
        ClassicalSort::ByName => out.sort_by(|a, b| a.sort_key.cmp(&b.sort_key)),
        ClassicalSort::ByCount => out.sort_by(|a, b| {
            b.recordings.len().cmp(&a.recordings.len()).then_with(|| a.sort_key.cmp(&b.sort_key))
        }),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;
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
        let mut st = CompositionsViewState::default();
        st.sort = ClassicalSort::ByCount;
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

    #[test]
    fn box_set_discs_join_one_recording() {
        for (raw, want) in [
            ("Complete Symphonies - CD 3", "Complete Symphonies"),
            ("Complete Symphonies, Disc 12", "Complete Symphonies"),
            ("Complete Symphonies CD2", "Complete Symphonies"),
            ("The Ring (Disc 4)", "The Ring"),
            ("CD 1", "CD 1"),
            ("Discovery", "Discovery"),
            ("Abcd 5", "Abcd 5"),
            ("Beethoven: Symphonies (1963)", "Beethoven: Symphonies (1963)"),
            ("Mahler 2 [Live]", "Mahler 2 [Live]"),
            ("Box (Remastered) - CD 1", "Box (Remastered)"),
        ] {
            assert_eq!(album_without_disc(raw), want, "{raw}");
        }
        let mut graph = ClassicalGraphIndex::default();
        let tracks: Vec<Track> = ["Box - CD 1", "Box - CD 2"].iter().enumerate().map(|(n, album)| {
            let mut t = mk(&format!("local-{n}"), "Act", "Solti", "Classical");
            t.album = (*album).into();
            graph.work_by_track.insert(t.id.clone(), ("w".into(), "Götterdämmerung".into(), "Wagner".into()));
            graph.year_by_track.insert(t.id.clone(), 1965 - n as u16);
            t
        }).collect();
        let cl = group_compositions(&tracks, &[], &graph, &CompositionsViewState::default());
        assert_eq!(cl[0].recordings.len(), 1);
        assert_eq!((cl[0].recordings[0].album.as_str(), cl[0].recordings[0].year), ("Box", Some(1964)));
    }

    #[test]
    fn recording_sorts() {
        let rec = |performer: &str, duration: f64, year: Option<u16>| Recording { album: String::new(), performer: performer.into(), track_indices: vec![], duration, year };
        let recs = [rec("Karajan", 300.0, Some(1977)), rec("abbado", 280.0, None), rec("Furtwängler", 320.0, Some(1951))];
        let names = |s: RecordingSort| s.apply(&recs).iter().map(|r| r.performer.clone()).collect::<Vec<_>>();
        assert_eq!(names(RecordingSort::Library), ["Karajan", "abbado", "Furtwängler"]);
        assert_eq!(names(RecordingSort::Performer), ["abbado", "Furtwängler", "Karajan"]);
        assert_eq!(names(RecordingSort::Year), ["Furtwängler", "Karajan", "abbado"]);
        assert_eq!(names(RecordingSort::Duration), ["abbado", "Karajan", "Furtwängler"]);
        assert_eq!(RecordingSort::Duration.next(), RecordingSort::Library);
    }
}
