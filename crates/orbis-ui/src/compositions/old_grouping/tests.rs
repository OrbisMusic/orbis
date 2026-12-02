#![allow(clippy::field_reassign_with_default)]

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
    let cl = group_compositions(&tracks, &[], &[], &graph, &st.query());
    assert_eq!(cl.len(), 2);
    assert_eq!(cl[1].title, "Symphony No. 9");
    assert_eq!(cl[1].composer, "Ludwig van Beethoven");
    assert_eq!(cl[1].recording_indices.len(), 2);
    assert_eq!(cl[1].duration, 420.0);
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
    let cl = group_compositions(&tracks, &[], &[], &graph, &st.query());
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
    let cl = group_compositions(&tracks, &[], &[], &graph, &CompositionsViewState::default().query());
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
    let all = group_compositions(&tracks, &[], &[], &graph, &st.query());
    let sym = all.iter().find(|g| g.key == "work:w-7").unwrap();
    assert_eq!(sym.catalog, "Op. 92");
    assert_eq!(sym.recordings[0].track_indices, [1, 2, 0], "movement 1, 2, 3 whatever the library order");
    let find = |q: &str| {
        let mut st = CompositionsViewState::default();
        st.filter = q.into();
        group_compositions(&tracks, &[], &[], &graph, &st.query()).into_iter().map(|g| g.title).collect::<Vec<_>>()
    };
    assert_eq!(find("op 92"), ["Symphony No. 7 in A major"], "tag catalogue, spacing ignored");
    assert_eq!(find("bwv1007"), ["Cello Suite No. 1, BWV 1007"], "catalogue inside the title");
    assert!(find("op9").is_empty(), "op9 must not hit Op. 92");
}

#[test]
fn reference_recording_plays_and_work_shuffle_keeps_movements_together() {
    let (tracks, graph) = classical_fixture();
    let groups = group_compositions(&tracks, &[], &[], &graph, &CompositionsViewState::default().query());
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
    let liked = group_compositions(&tracks, &[], &["work:w-7".to_string()], &graph, &fav.query());
    assert_eq!(liked.len(), 1, "a favourited work passes the ♥ filter without liked tracks");
}
