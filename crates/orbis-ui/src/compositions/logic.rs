use crate::composers::logic::{ClassicalGroup, ClassicalSort, ClassicalViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::library_logic::{fisher_yates_shuffle, is_hires_track};
use orbis_types::ClassicalGraphIndex;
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
    /// Catalogue number from the work tags ("BWV 1007"); empty when untagged.
    pub catalog: String,
    /// Every track of the work, flat (play-all, liked filter).
    pub recording_indices: Vec<usize>,
    /// The same tracks split into performances: one per (album, artist).
    pub recordings: Vec<Recording>,
}

/// One performance of a work: its movements from one album by one performer.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Stable identity (album without disc marker | artist, lowercase), used to pin a reference recording.
    pub key: String,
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

    /// The recordings in this order with the pinned reference first; ties keep library order.
    pub fn apply<'a>(self, recs: &'a [Recording], pinned: Option<&str>) -> Vec<&'a Recording> {
        let mut out: Vec<&Recording> = recs.iter().collect();
        match self {
            Self::Library => {}
            Self::Performer => out.sort_by_cached_key(|r| r.performer.to_lowercase()),
            Self::Year => out.sort_by_key(|r| r.year.unwrap_or(u16::MAX)),
            Self::Duration => out.sort_by(|a, b| a.duration.total_cmp(&b.duration)),
        }
        out.sort_by_key(|r| Some(r.key.as_str()) != pinned);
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
pub(crate) fn album_without_disc(album: &str) -> &str {
    const SEP: [char; 6] = [' ', ',', '-', ':', '/', '–'];
    let trimmed = album.trim_end();
    if trimmed.ends_with([')', ']'])
        && let Some(open) = trimmed.rfind(['(', '['])
        && is_disc_marker(&trimmed[open + 1..trimmed.len() - 1])
    {
        let head = trimmed[..open].trim_end();
        if !head.is_empty() {
            return head;
        }
    }
    // ASCII lowering keeps byte offsets valid for slicing `trimmed`.
    let lower = trimmed.to_ascii_lowercase();
    for marker in ["cd", "disc", "disk"] {
        if let Some(at) = lower.rfind(marker)
            && at > 0
            && trimmed[..at].ends_with(SEP)
            && is_disc_marker(&trimmed[at..])
        {
            let head = trimmed[..at].trim_end_matches(SEP);
            if !head.is_empty() {
                return head;
            }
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
        let at = *idx.entry(k.clone()).or_insert_with(|| {
            let performer = graph.performers_by_track.get(&t.id).filter(|v| !v.is_empty()).map_or_else(|| t.artist.clone(), |v| v.join(" · "));
            out.push(Recording { key: format!("{}|{}", k.0, k.1), album: album.to_string(), performer, track_indices: Vec::new(), duration: 0.0, year: None });
            out.len() - 1
        });
        let rec = &mut out[at];
        rec.track_indices.push(i);
        rec.duration += t.duration;
        if let Some(&y) = graph.year_by_track.get(&t.id) {
            rec.year = Some(rec.year.map_or(y, |old| old.min(y)));
        }
    }
    // Library order is not movement order (discs, odd track numbers); untagged movements keep theirs at the end.
    for rec in &mut out {
        rec.track_indices.sort_by_key(|&i| graph.movement_idx_by_track.get(&tracks[i].id).copied().unwrap_or(u32::MAX));
    }
    out
}

/// "BWV 1007", "bwv1007", "K. 550" -> "bwv1007" / "k550": lowercase letters and digits only.
fn catalog_norm(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// `needle` inside `hay` not followed by another digit, so "op12" does not hit "op125".
fn catalog_hit(hay: &str, needle: &str) -> bool {
    hay.match_indices(needle).any(|(i, _)| !hay[i + needle.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// The recording to play for a work: the pinned reference when it still exists, else the first.
pub fn reference_recording<'a>(g: &'a CachedCompositionGroup, pinned: Option<&str>) -> Option<&'a Recording> {
    pinned.and_then(|k| g.recordings.iter().find(|r| r.key == k)).or_else(|| g.recordings.first())
}

/// Track indices to play a list of works: one recording each (the reference), movements together and
/// in order. `shuffle_seed` shuffles the works, never the movements.
pub fn work_queue(groups: &[CachedCompositionGroup], pinned: &std::collections::BTreeMap<String, String>, shuffle_seed: Option<u64>) -> Vec<usize> {
    let mut picks: Vec<&Recording> = groups.iter().filter_map(|g| reference_recording(g, pinned.get(&g.key).map(String::as_str))).collect();
    if let Some(seed) = shuffle_seed {
        fisher_yates_shuffle(&mut picks, seed);
    }
    picks.into_iter().flat_map(|r| r.track_indices.iter().copied()).collect()
}

pub type CompositionsViewState = ClassicalViewState<CachedCompositionGroup>;

impl ClassicalGroup for CachedCompositionGroup {
    fn build(tracks: &[Track], liked: &[String], liked_works: &[String], graph: &ClassicalGraphIndex, st: &ClassicalViewState<Self>) -> Vec<Self> {
        group_compositions(tracks, liked, liked_works, graph, st)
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
    liked_works: &[String],
    graph: &ClassicalGraphIndex,
    st: &CompositionsViewState,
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
            // Title-only groups are separate tracks, so each one is its own recording.
            let recordings = if key.starts_with("work:") {
                group_recordings(tracks, &list, graph)
            } else {
                list.iter()
                    .map(|&i| Recording {
                        key: tracks[i].id.clone(),
                        album: tracks[i].album.clone(),
                        performer: tracks[i].artist.clone(),
                        track_indices: vec![i],
                        duration: tracks[i].duration,
                        year: None,
                    })
                    .collect()
            };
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
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::rc::Rc;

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
        let cl = st.grouped(&tracks, &[], &[], &graph, 1, 0);
        assert_eq!(cl.len(), 2);
        assert_eq!(cl[1].title, "Symphony No. 9");
        assert_eq!(cl[1].composer, "Ludwig van Beethoven");
        assert_eq!(cl[1].recording_indices.len(), 2);
        assert_eq!(cl[1].duration, 420.0);
        assert!(Rc::ptr_eq(&cl, &st.grouped(&tracks, &[], &[], &graph, 1, 0)));
    }

    #[test]
    fn work_groups_tracks_into_recordings() {
        let mut tracks = Vec::new();
        let mut graph = ClassicalGraphIndex::default();
        for (n, (album, artist)) in [("A", "Karajan"); 4].into_iter().chain([("B", "Abbado"); 3]).enumerate() {
            let mut t = mk(&format!("local-{n}"), &format!("Mvt {n}"), artist, "Classical");
            t.album = album.into();
            graph.work_by_track.insert(t.id.clone(), ("w-5".into(), "Symphony No. 5".into(), "Beethoven".into()));
            if album == "B" {
                graph.performers_by_track.insert(t.id.clone(), vec!["Claudio Abbado".into(), "Wiener Philharmoniker".into()]);
            }
            tracks.push(t);
        }
        tracks.push(mk("local-x", "Solo piece", "Someone", "Classical"));
        let mut st = CompositionsViewState::default();
        st.sort = ClassicalSort::ByCount;
        let cl = group_compositions(&tracks, &[], &[], &graph, &st);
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
        let tracks: Vec<Track> = ["Box - CD 1", "Box - CD 2"]
            .iter()
            .enumerate()
            .map(|(n, album)| {
                let mut t = mk(&format!("local-{n}"), "Act", "Solti", "Classical");
                t.album = (*album).into();
                graph.work_by_track.insert(t.id.clone(), ("w".into(), "Götterdämmerung".into(), "Wagner".into()));
                graph.year_by_track.insert(t.id.clone(), 1965 - n as u16);
                t
            })
            .collect();
        let cl = group_compositions(&tracks, &[], &[], &graph, &CompositionsViewState::default());
        assert_eq!(cl[0].recordings.len(), 1);
        assert_eq!((cl[0].recordings[0].album.as_str(), cl[0].recordings[0].year), ("Box", Some(1964)));
    }

    #[test]
    fn recording_sorts() {
        let rec = |performer: &str, duration: f64, year: Option<u16>| Recording {
            key: performer.to_lowercase(),
            album: String::new(),
            performer: performer.into(),
            track_indices: vec![],
            duration,
            year,
        };
        let recs = [rec("Karajan", 300.0, Some(1977)), rec("abbado", 280.0, None), rec("Furtwängler", 320.0, Some(1951))];
        let names = |s: RecordingSort| s.apply(&recs, None).iter().map(|r| r.performer.clone()).collect::<Vec<_>>();
        assert_eq!(names(RecordingSort::Library), ["Karajan", "abbado", "Furtwängler"]);
        assert_eq!(names(RecordingSort::Performer), ["abbado", "Furtwängler", "Karajan"]);
        assert_eq!(names(RecordingSort::Year), ["Furtwängler", "Karajan", "abbado"]);
        assert_eq!(names(RecordingSort::Duration), ["abbado", "Karajan", "Furtwängler"]);
        assert_eq!(RecordingSort::Duration.next(), RecordingSort::Library);
        let pinned: Vec<_> = RecordingSort::Year.apply(&recs, Some("abbado")).iter().map(|r| r.performer.clone()).collect();
        assert_eq!(pinned, ["abbado", "Furtwängler", "Karajan"], "the pinned reference leads any sort");
    }

    /// Two works: a 3-movement symphony in two recordings (tracks out of movement order) and a single piece.
    fn classical_fixture() -> (Vec<Track>, ClassicalGraphIndex) {
        let mut graph = ClassicalGraphIndex::default();
        let mut tracks = Vec::new();
        for (n, (album, artist, mv)) in
            [("A", "Karajan", 3), ("A", "Karajan", 1), ("A", "Karajan", 2), ("B", "Abbado", 1), ("B", "Abbado", 2), ("B", "Abbado", 3)].into_iter().enumerate()
        {
            let mut t = mk(&format!("local-{n}"), &format!("Mvt {mv}"), artist, "Classical");
            t.album = album.into();
            graph.work_by_track.insert(t.id.clone(), ("w-7".into(), "Symphony No. 7 in A major".into(), "Beethoven".into()));
            graph.movement_idx_by_track.insert(t.id.clone(), mv);
            tracks.push(t);
        }
        graph.catalog_by_work.insert("w-7".into(), "Op. 92".into());
        let mut solo = mk("local-9", "Cello Suite No. 1, BWV 1007", "Fournier", "Classical");
        solo.album = "Suites".into();
        tracks.push(solo);
        (tracks, graph)
    }

    #[test]
    fn movements_play_in_order_and_catalogue_numbers_search() {
        let (tracks, graph) = classical_fixture();
        let st = CompositionsViewState::default();
        let all = group_compositions(&tracks, &[], &[], &graph, &st);
        let sym = all.iter().find(|g| g.key == "work:w-7").unwrap();
        assert_eq!(sym.catalog, "Op. 92");
        assert_eq!(sym.recordings[0].track_indices, [1, 2, 0], "movement 1, 2, 3 whatever the library order");
        let find = |q: &str| {
            let mut st = CompositionsViewState::default();
            st.filter = q.into();
            group_compositions(&tracks, &[], &[], &graph, &st).into_iter().map(|g| g.title).collect::<Vec<_>>()
        };
        assert_eq!(find("op 92"), ["Symphony No. 7 in A major"], "tag catalogue, spacing ignored");
        assert_eq!(find("bwv1007"), ["Cello Suite No. 1, BWV 1007"], "catalogue inside the title");
        assert!(find("op9").is_empty(), "op9 must not hit Op. 92");
    }

    #[test]
    fn reference_recording_plays_and_work_shuffle_keeps_movements_together() {
        let (tracks, graph) = classical_fixture();
        let groups = group_compositions(&tracks, &[], &[], &graph, &CompositionsViewState::default());
        let sym = groups.iter().find(|g| g.key == "work:w-7").unwrap();
        assert_eq!(reference_recording(sym, None).unwrap().performer, "Karajan", "no pin: the first recording");
        assert_eq!(reference_recording(sym, Some("b|abbado")).unwrap().performer, "Abbado");
        assert_eq!(reference_recording(sym, Some("gone|x")).unwrap().performer, "Karajan", "a stale pin falls back");

        let pins = std::collections::BTreeMap::from([("work:w-7".to_string(), "b|abbado".to_string())]);
        for seed in 0..8 {
            let q = work_queue(&groups, &pins, Some(seed));
            assert_eq!(q.len(), 4, "one recording per work: 3 movements + 1 piece");
            let at = q.iter().position(|&i| i == 3).unwrap();
            assert_eq!(&q[at..at + 3], [3, 4, 5], "Abbado's movements stay together and in order");
        }
        assert_eq!(work_queue(&groups, &pins, None).len(), 4);
        let mut fav = CompositionsViewState::default();
        fav.fav_only = true;
        let liked = group_compositions(&tracks, &[], &["work:w-7".to_string()], &graph, &fav);
        assert_eq!(liked.len(), 1, "a favourited work passes the ♥ filter without liked tracks");
    }
}
