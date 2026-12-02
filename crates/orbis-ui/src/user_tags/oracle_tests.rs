#![allow(clippy::unwrap_used)]

use super::state::{TAG_SWATCHES, UserTagSort, filter_and_sort_tags};
use crate::library_logic::track_matches_query;
use orbis_types::{Track, UserTag};
use std::collections::{HashMap, HashSet};

const NAMES: [&str; 6] = ["Late Night", "Nhạc Đêm", "jazz vibes", "Hi-Res 24", "Vinyl Rip", "Focus Flow"];

fn oracle_inputs() -> (Vec<Track>, HashMap<String, usize>, Vec<UserTag>) {
    let tracks = crate::tracks::query_equivalence_tests::fixture(2_000);
    let idx: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
    let tags: Vec<UserTag> = (0..24)
        .map(|k| {
            let mut track_ids: Vec<String> = tracks.iter().skip(k * 3).step_by(29 + (k % 5)).map(|t| t.id.clone()).collect();
            if k % 4 == 0 {
                track_ids.insert(1, "gone-offline".into());
            }
            UserTag { id: format!("tag-{k:02}"), name: format!("{} #{k}", NAMES[k % NAMES.len()]), color_hex: TAG_SWATCHES[k % TAG_SWATCHES.len()], track_ids }
        })
        .collect();
    (tracks, idx, tags)
}

fn digest_ids(ids: &[String]) -> String {
    let mut h = blake3::Hasher::new();
    for id in ids {
        h.update(id.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

fn summarize(label: &str, items: &[String]) -> String {
    let first20 = items.iter().take(20).cloned().collect::<Vec<_>>().join(",");
    format!("{label}|{}|{}|{first20}", items.len(), digest_ids(items))
}

fn collect_cases() -> Vec<String> {
    let (tracks, idx, tags) = oracle_inputs();
    let mut rows = Vec::new();
    for (name, sort, q) in [
        ("by_name", UserTagSort::ByName, ""),
        ("by_tracks", UserTagSort::ByTracks, ""),
        ("filter_night", UserTagSort::ByName, "night"),
        ("filter_nhac", UserTagSort::ByTracks, "nhạc"),
    ] {
        let ids: Vec<String> = filter_and_sort_tags(&tags, sort, q).into_iter().map(|t| t.id.clone()).collect();
        rows.push(summarize(&format!("tags:{name}"), &ids));
    }

    for k in [0usize, 1, 8] {
        let tag = &tags[k];
        let resolved: Vec<String> = tag.track_ids.iter().filter_map(|id| idx.get(id).map(|&i| tracks[i].id.clone())).collect();
        rows.push(summarize(&format!("detail:{}", tag.id), &resolved));
    }

    let total_tagged: usize = tags.iter().map(|t| t.track_ids.len()).sum();
    let mut seen_covers = HashSet::new();
    let vault_covers: Vec<String> = tags
        .iter()
        .flat_map(|t| t.track_ids.iter())
        .filter_map(|id| idx.get(id).map(|&i| &tracks[i]))
        .filter(|tr| seen_covers.insert(tr.cover_path.as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_else(|| tr.id.clone())))
        .take(4)
        .map(|tr| tr.id.clone())
        .collect();
    rows.push(format!("vault|{}|{total_tagged}|{}", tags.len(), vault_covers.join(",")));
    rows
}

const GOLDEN: &str = "\
tags:by_name|24|d745ac35e44a8792|tag-11,tag-17,tag-23,tag-05,tag-15,tag-21,tag-03,tag-09,tag-14,tag-02,tag-20,tag-08,tag-00,tag-12,tag-18,tag-06,tag-01,tag-13,tag-19,tag-07
tags:by_tracks|24|61bf7ee201004588|tag-00,tag-05,tag-15,tag-20,tag-10,tag-06,tag-01,tag-16,tag-11,tag-21,tag-02,tag-12,tag-07,tag-17,tag-03,tag-08,tag-22,tag-13,tag-04,tag-23
tags:filter_night|4|8dcf038095597de4|tag-00,tag-12,tag-18,tag-06
tags:filter_nhac|4|577f49a49efa28eb|tag-01,tag-07,tag-13,tag-19
detail:tag-00|69|14870b5d460c2f67|seed-0,local-29,local-58,seed-87,local-116,local-145,seed-174,local-203,local-232,seed-261,local-290,local-319,seed-348,local-377,local-406,seed-435,local-464,local-493,seed-522,local-551
detail:tag-01|67|238baa5d49191371|seed-3,seed-33,seed-63,seed-93,seed-123,seed-153,seed-183,seed-213,seed-243,seed-273,seed-303,seed-333,seed-363,seed-393,seed-423,seed-453,seed-483,seed-513,seed-543,seed-573
detail:tag-08|62|ecb36fca27ae57cd|seed-24,local-56,local-88,seed-120,local-152,local-184,seed-216,local-248,local-280,seed-312,local-344,local-376,seed-408,local-440,local-472,seed-504,local-536,local-568,seed-600,local-632
vault|24|1546|seed-0,local-29,local-58,seed-87
";

#[test]
fn user_tags_match_old_selection() {
    let actual = collect_cases();
    if GOLDEN.is_empty() {
        panic!("GOLDEN:\n{}", actual.join("\n"));
    }
    let expected: Vec<&str> = GOLDEN.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(actual.len(), expected.len());
    for (got, want) in actual.iter().zip(expected) {
        assert_eq!(got, want);
    }
}

/// The picker's matches come from the catalog now: the same first twelve as the in-memory filter listed.
#[test]
fn picker_matches_old_selection() {
    let (tracks, _, _) = oracle_inputs();
    let lib = crate::tracks::query_equivalence_tests::library_of("tags-picker", tracks.clone(), Default::default());
    for q in ["", "miles", "nhạc", "jazz", "zzzz"] {
        let ql = q.trim().to_lowercase();
        let old: Vec<String> = tracks.iter().filter(|tr| ql.is_empty() || track_matches_query(tr, &ql)).take(12).map(|tr| tr.id.clone()).collect();
        let query = orbis_types::library_query::LibraryQuery { any_q: ql, sort: orbis_types::library_query::QuerySort::Index, ..Default::default() };
        let new: Vec<String> = crate::tracks::query_equivalence_tests::query_ids(&lib, &query).into_iter().take(12).collect();
        assert_eq!(new, old, "picker:{q}");
    }
}
