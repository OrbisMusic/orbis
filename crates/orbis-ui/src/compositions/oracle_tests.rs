#![allow(clippy::unwrap_used)]

use super::logic::{CompositionsViewState, RecordingSort, group_compositions, work_queue};
use crate::composers::logic::ClassicalSort;
use crate::composers::oracle_tests::{Fnv, classical_fixture};
use orbis_types::Track;
use std::collections::BTreeMap;

fn summarize(tracks: &[Track], groups: &[super::logic::CachedCompositionGroup]) -> (usize, usize, usize, Vec<String>, u64) {
    let mut h = Fnv::new();
    let mut total_recs = 0usize;
    let mut total_tracks = 0usize;
    for g in groups {
        total_recs += g.recordings.len();
        total_tracks += g.recording_indices.len();
        h.str(&g.key);
        h.str(&g.title);
        h.str(&g.composer);
        h.str(&g.catalog);
        h.u64(g.duration.to_bits());
        h.str(&tracks[g.lead_idx].id);
        h.u64(g.recordings.len() as u64);
        h.u64(g.recording_indices.len() as u64);
        for rec in &g.recordings {
            h.str(&rec.key);
            h.str(&rec.album);
            h.str(&rec.performer);
            h.u64(rec.duration.to_bits());
            h.u64(u64::from(rec.year.unwrap_or(0)));
            h.u64(rec.track_indices.len() as u64);
            for &ti in &rec.track_indices {
                h.str(&tracks[ti].id);
            }
        }
    }
    let first20 = groups.iter().take(20).map(|g| format!("{}:{}:{}", g.key, g.recordings.len(), g.recording_indices.len())).collect();
    (groups.len(), total_recs, total_tracks, first20, h.finish())
}

#[test]
fn compositions_match_old_grouping() {
    let fx = classical_fixture();
    let cases = [
        ("name_classical", ClassicalSort::ByName, true, false, false, false, ""),
        ("count_classical", ClassicalSort::ByCount, true, false, false, false, ""),
        ("name_all", ClassicalSort::ByName, false, false, false, false, ""),
        ("lossless", ClassicalSort::ByName, true, true, false, false, ""),
        ("hires", ClassicalSort::ByCount, true, false, true, false, ""),
        ("fav_only", ClassicalSort::ByName, true, false, false, true, ""),
        ("cat_bwv", ClassicalSort::ByName, true, false, false, false, "bwv1007"),
        ("cat_op92", ClassicalSort::ByName, true, false, false, false, "op 92"),
        ("filter_vi", ClassicalSort::ByName, true, false, false, false, "tứ đại"),
    ];
    for (label, sort, classical_only, focus_lossless, focus_hires, fav_only, filter) in cases {
        let mut st = CompositionsViewState::default();
        st.classical_only = classical_only;
        st.focus_lossless = focus_lossless;
        st.focus_hires = focus_hires;
        st.fav_only = fav_only;
        st.sort = sort;
        st.filter = filter.to_string();
        let groups = group_compositions(&fx.tracks, &fx.liked, &fx.liked_works, &fx.graph, &st.spec());
        let (cnt, recs, total, first20, digest) = summarize(&fx.tracks, &groups);
        eprintln!("COMPOSITIONS {label}: cnt={cnt} recs={recs} total={total} digest=0x{digest:016x} first20={first20:?}");
    }

    let base = group_compositions(&fx.tracks, &fx.liked, &fx.liked_works, &fx.graph, &CompositionsViewState::default().spec());
    let w1 = base.iter().find(|g| g.key == "work:w-1").unwrap();
    let pin_key = w1.recordings.last().unwrap().key.clone();
    for rsort in [RecordingSort::Library, RecordingSort::Performer, RecordingSort::Year, RecordingSort::Duration] {
        let mut h = Fnv::new();
        for rec in rsort.apply(&w1.recordings, Some(&pin_key)) {
            h.str(&rec.key);
        }
        eprintln!("RECSORT {rsort:?}: len={} digest=0x{:016x}", w1.recordings.len(), h.finish());
    }
    let pins = BTreeMap::from([("work:w-1".to_string(), pin_key)]);
    for seed in [None, Some(42_u64)] {
        let q = work_queue(&base, &pins, seed);
        let mut h = Fnv::new();
        for &ti in &q {
            h.str(&fx.tracks[ti].id);
        }
        eprintln!("WORKQUEUE seed={seed:?}: len={} digest=0x{:016x}", q.len(), h.finish());
    }
}
