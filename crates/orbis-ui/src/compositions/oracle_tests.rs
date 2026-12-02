//! The Compositions listing must show what the page's former in-memory grouping showed, for every sort and filter.
#![allow(clippy::unwrap_used)]

use super::logic::{RecordingSort, work_recordings};
use super::old_grouping::{group_compositions, work_queue};
use crate::composers::logic::ClassicalSort;
use crate::composers::oracle_fixture::classical_library;
use crate::composers::oracle_tests::{CASES, query_of};
use orbis_types::classical_view::{ClassicalKind, ClassicalQuery, WorkRow};
use orbis_types::library_query::Listing;
use std::collections::BTreeMap;

const WORK_CASES: [(&str, ClassicalSort, bool, bool, bool, bool, &str); 3] = [
    ("cat_bwv", ClassicalSort::ByName, true, false, false, false, "bwv1007"),
    ("cat_op92", ClassicalSort::ByName, true, false, false, false, "op 92"),
    ("filter_vi", ClassicalSort::ByName, true, false, false, false, "tứ đại"),
];

#[test]
fn compositions_match_old_grouping() {
    let lib = classical_library("compositions");
    let fx = &lib.fx;
    for case in CASES.iter().chain(&WORK_CASES) {
        // The page adds the favourited works to the query with the ♥ filter on.
        let q = ClassicalQuery { liked_works: if case.5 { fx.liked_works.clone() } else { Vec::new() }, ..query_of(case) };
        let old = group_compositions(&fx.tracks, &fx.liked, &fx.liked_works, &fx.graph, &q);
        let info = lib.store.open_listing(&Listing::Compositions(q.clone())).unwrap();
        let new: Vec<WorkRow> = (0..).map(|p| lib.store.work_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
        assert_eq!(info.total as usize, old.len(), "{}: count", case.0);
        for (i, (o, n)) in old.iter().zip(&new).enumerate() {
            let label = format!("{} #{i} {}", case.0, o.key);
            let want = (&o.key, &o.title, &o.composer, &o.catalog, o.recording_indices.len() as u64, o.recordings.len() as u64, &fx.tracks[o.lead_idx].id);
            assert_eq!(want, (&n.key, &n.title, &n.composer, &n.catalog, n.track_count, n.recording_count, &n.lead_id), "{label}");
            assert!((o.duration - n.duration).abs() < 1e-6, "{label}: duration {} vs {}", o.duration, n.duration);
        }
        // An open work: its tracks group into the same recordings, and its place in the list is its position.
        for (at, (o, n)) in old.iter().zip(&new).enumerate().step_by(7) {
            let rows = lib.store.classical_group(ClassicalKind::Composition, &q, &n.key).unwrap();
            assert_eq!(rows.rank, Some(at as u64), "{}: rank of {}", case.0, n.key);
            let all: Vec<usize> = (0..rows.tracks.len()).collect();
            let recordings = work_recordings(&n.key, &rows.tracks, &all, &fx.graph);
            let ids = |tracks: &[orbis_types::Track], r: &super::logic::Recording| r.track_indices.iter().map(|&i| tracks[i].id.clone()).collect::<Vec<_>>();
            assert_eq!(recordings.len(), o.recordings.len(), "{}: {}", case.0, n.key);
            for (rec, old_rec) in recordings.iter().zip(&o.recordings) {
                assert_eq!(
                    (&rec.key, &rec.performer, rec.year, ids(&rows.tracks, rec)),
                    (&old_rec.key, &old_rec.performer, old_rec.year, ids(&fx.tracks, old_rec))
                );
            }
        }
    }
}

#[test]
fn compositions_play_one_recording_per_work() {
    let lib = classical_library("compositions-fill");
    let fx = &lib.fx;
    let q = ClassicalQuery::default();
    let base = group_compositions(&fx.tracks, &fx.liked, &fx.liked_works, &fx.graph, &q);
    let w1 = base.iter().find(|g| g.key == "work:w-1").unwrap();
    let pins = BTreeMap::from([("work:w-1".to_string(), w1.recordings.last().unwrap().key.clone())]);
    for seed in [None, Some(42_u64)] {
        let want: Vec<&str> = work_queue(&base, &pins, seed).into_iter().map(|i| fx.tracks[i].id.as_str()).collect();
        let entries = lib.db.fill_queue_compositions(&q, &pins, seed, None, |_| true).unwrap();
        let got = lib.db.ids_for_rows(&entries.iter().map(|e| e.row).collect::<Vec<_>>()).unwrap();
        assert_eq!(got, want, "seed {seed:?}");
    }
    // The recordings sort as before whatever the pin.
    let keys =
        |sort: RecordingSort| sort.apply(&w1.recordings, pins.get("work:w-1").map(String::as_str)).into_iter().map(|r| r.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(RecordingSort::Library)[0], pins["work:w-1"], "the pinned reference leads");
}
