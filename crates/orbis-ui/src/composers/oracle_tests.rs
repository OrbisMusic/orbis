//! The Composers listing must show what the page's former in-memory grouping showed, for every sort and filter.
#![allow(clippy::unwrap_used)]

use super::logic::ComposersViewState;
use super::old_grouping::group_composers;
use super::oracle_fixture::{ORACLE_TRACK_COUNT, classical_library};
use orbis_types::classical_view::{ClassicalKind, ClassicalQuery, ClassicalSort};
use orbis_types::library_query::{GroupRow, Listing};

/// `(label, sort, classical_only, lossless, hires, fav_only, filter)`.
pub(crate) const CASES: [(&str, ClassicalSort, bool, bool, bool, bool, &str); 9] = [
    ("name_classical", ClassicalSort::ByName, true, false, false, false, ""),
    ("count_classical", ClassicalSort::ByCount, true, false, false, false, ""),
    ("name_all", ClassicalSort::ByName, false, false, false, false, ""),
    ("lossless", ClassicalSort::ByName, true, true, false, false, ""),
    ("hires", ClassicalSort::ByCount, true, false, true, false, ""),
    ("fav_only", ClassicalSort::ByName, true, false, false, true, ""),
    ("filter_vi", ClassicalSort::ByName, true, false, false, false, " Đặng "),
    ("filter_bach", ClassicalSort::ByName, false, false, false, false, "bach"),
    ("everything_count", ClassicalSort::ByCount, false, true, true, true, ""),
];

pub(crate) fn query_of(case: &(&str, ClassicalSort, bool, bool, bool, bool, &str)) -> ClassicalQuery {
    let (_, sort, classical_only, focus_lossless, focus_hires, fav_only, filter) = *case;
    ClassicalQuery { classical_only, focus_lossless, focus_hires, fav_only, sort, filter: filter.into(), liked_works: Vec::new() }
}

#[test]
fn composers_match_old_grouping() {
    let lib = classical_library("composers");
    assert_eq!(lib.fx.tracks.len(), ORACLE_TRACK_COUNT);
    for case in &CASES {
        let q = query_of(case);
        let mut st = ComposersViewState::default();
        (st.classical_only, st.focus_lossless, st.focus_hires, st.fav_only, st.sort, st.filter) =
            (q.classical_only, q.focus_lossless, q.focus_hires, q.fav_only, q.sort, q.filter.clone());
        let old = group_composers(&lib.fx.tracks, &lib.fx.liked, &lib.fx.graph, &st.query());
        let info = lib.store.open_listing(&Listing::Composers(q.clone())).unwrap();
        let new: Vec<GroupRow> = (0..).map(|p| lib.store.group_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
        assert_eq!(info.total as usize, old.len(), "{}: count", case.0);
        for (i, (o, n)) in old.iter().zip(&new).enumerate() {
            let want = (&o.name, o.track_indices.len() as u64, o.album_count as u64, &lib.fx.tracks[o.lead_idx].id);
            assert_eq!(want, (&n.name, n.track_count, n.album_count, &n.lead_id), "{} #{i}", case.0);
            assert_eq!(n.key, o.sort_key, "{} #{i}", case.0);
        }
        // The open composer's tracks are the group's, in library order.
        if let Some((o, n)) = old.first().zip(new.first()) {
            let ids = lib.store.classical_group(ClassicalKind::Composer, &q, &n.key).unwrap().tracks.into_iter().map(|t| t.id).collect::<Vec<_>>();
            assert_eq!(ids, o.track_indices.iter().map(|&i| lib.fx.tracks[i].id.clone()).collect::<Vec<_>>(), "{}: tracks", case.0);
        }
    }
}

#[test]
fn composers_play_in_the_grids_order() {
    let lib = classical_library("composers-fill");
    let q = ClassicalQuery::default();
    let old = group_composers(&lib.fx.tracks, &lib.fx.liked, &lib.fx.graph, &ComposersViewState::default().query());
    let want: Vec<&str> = old.iter().flat_map(|g| g.track_indices.iter().map(|&i| lib.fx.tracks[i].id.as_str())).collect();
    let entries = lib.db.fill_queue_composers(&q, None, |_| true).unwrap();
    let got = lib.db.ids_for_rows(&entries.iter().map(|e| e.row).collect::<Vec<_>>()).unwrap();
    assert_eq!(got, want);
}
