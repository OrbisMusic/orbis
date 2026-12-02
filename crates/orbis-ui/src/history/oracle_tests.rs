#![allow(clippy::unwrap_used)]

use super::state::{HistoryViewState, MAX_HISTORY_ENTRIES, calc_played_pct, filter_history, format_played_ago};
use orbis_types::{LocaleId, PlayHistoryEntry, Track};
use std::collections::{HashMap, HashSet};

const NOW: u64 = 1_700_000_000;

fn oracle_inputs() -> (Vec<Track>, HashMap<String, usize>, Vec<PlayHistoryEntry>) {
    let tracks = crate::tracks::query_equivalence_tests::fixture(2_000);
    let idx: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
    let entries: Vec<PlayHistoryEntry> = (0..MAX_HISTORY_ENTRIES)
        .map(|k| {
            let id = (MAX_HISTORY_ENTRIES - k) as u64;
            let track_id = if k % 33 == 5 { format!("gone-offline-{k}") } else { tracks[(k * 17) % tracks.len()].id.clone() };
            PlayHistoryEntry { id, track_id, played_at_unix: NOW - (k as u64 * 1_800), played_pct: (10 + (k * 13) % 91) as u8, duration: 180.0 }
        })
        .collect();
    (tracks, idx, entries)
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
    let (tracks, idx, entries) = oracle_inputs();
    let lookup = |id: &str| idx.get(id).map(|&i| &tracks[i]);
    let mut rows = Vec::new();

    for q in ["", "miles", "nhạc", "blue", "local"] {
        let eids: Vec<String> = filter_history(&entries, q, lookup).into_iter().map(|e| e.id.to_string()).collect();
        rows.push(summarize(&format!("filter:{q}"), &eids));
    }

    let mut seen = HashSet::new();
    let unique_tids: Vec<String> =
        entries.iter().filter(|e| lookup(&e.track_id).is_some()).filter(|e| seen.insert(e.track_id.clone())).map(|e| e.track_id.clone()).collect();
    rows.push(summarize("unique_tracks", &unique_tids));

    let view = HistoryViewState::from_existing(&entries);
    let ages: Vec<String> = [0, 1, 4, 50, 200].into_iter().map(|i| format_played_ago(entries[i].played_at_unix, NOW, LocaleId::En)).collect();
    let pcts = [calc_played_pct(0.0, 200.0), calc_played_pct(126.0, 210.0), calc_played_pct(250.0, 210.0), calc_played_pct(10.0, 0.05)];
    rows.push(format!("meta|{}|{}|{}|{pcts:?}", entries.len(), view.next_id, ages.join(",")));
    rows
}

const GOLDEN: &str = "\
filter:|485|081872a9fa2d3269|500,499,498,497,496,494,493,492,491,490,489,488,487,486,485,484,483,482,481,480
filter:miles|139|dab38ad60ee05d97|500,493,488,486,481,479,474,472,467,465,460,458,453,451,446,444,439,437,432,430
filter:nhạc|162|c606d2ea9d174825|498,497,492,491,486,485,480,479,474,473,468,467,461,456,455,450,449,444,443,438
filter:blue|218|bcab63d928b21692|500,497,494,492,491,488,485,483,482,479,476,474,473,470,467,465,464,461,458,456
filter:local|83|afcd7f4aa13ae1f2|499,493,487,481,475,469,463,457,451,445,439,433,427,421,415,409,403,397,391,385
unique_tracks|485|af587ce5a67339d1|seed-0,local-17,local-34,seed-51,local-68,seed-102,local-119,local-136,seed-153,local-170,local-187,seed-204,local-221,local-238,seed-255,local-272,local-289,seed-306,local-323,local-340
meta|500|501|Just now,30 minutes ago,2 hours ago,Yesterday,4 days ago|[0, 60, 100, 0]
";

#[test]
fn history_match_old_selection() {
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
