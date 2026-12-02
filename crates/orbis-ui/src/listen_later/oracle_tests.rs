#![allow(clippy::unwrap_used)]

//! Listen Later: the filters and ages are unchanged; an album or artist item's tracks come from the catalog now and
//! must equal what the in-memory pass over the library collected.

use super::ops::item_query;
use super::state::{ListenLaterFilterKind, filter_listen_later, format_added_ago, item_uid};
use crate::tracks::query_equivalence_tests::{fixture, library_of, query_ids};
use orbis_types::{ListenLaterItem, ListenLaterKind, LocaleId, Track};

const NOW: u64 = 1_700_000_000;

fn item(kind: ListenLaterKind, key: &str, title: &str, added: u64) -> ListenLaterItem {
    ListenLaterItem { kind, key: key.into(), title: title.into(), subtitle: String::new(), added_at_unix: added }
}

fn items(tracks: &[Track]) -> Vec<ListenLaterItem> {
    let mut items: Vec<ListenLaterItem> =
        (0..24).map(|k| item(ListenLaterKind::Track, &tracks[k * 73].id, &tracks[k * 73].title, NOW - k as u64 * 1_900)).collect();
    for (k, tr) in [&tracks[0], &tracks[1], &tracks[5]].iter().enumerate() {
        items.push(item(ListenLaterKind::Album, &tr.cluster_key().to_uppercase(), &tr.album, NOW - (k as u64 + 1) * 7_200));
    }
    items.push(item(ListenLaterKind::Album, "missing-album", "Missing", NOW - 200_000));
    for (k, artist) in ["Miles Davis", "  ZETA  ", "Nobody"].iter().enumerate() {
        items.push(item(ListenLaterKind::Artist, &artist.trim().to_lowercase(), artist.trim(), NOW - (k as u64 + 1) * 90_000));
    }
    items
}

/// Albums match on cluster key, artists on the trimmed artist tag, both case-insensitive (the old in-memory pass).
fn old_tracks(tracks: &[Track], item: &ListenLaterItem) -> Vec<String> {
    let matches = |t: &Track| match item.kind {
        ListenLaterKind::Track => t.id == item.key,
        ListenLaterKind::Album => t.cluster_key().eq_ignore_ascii_case(&item.key),
        ListenLaterKind::Artist => t.artist.trim().eq_ignore_ascii_case(&item.key),
    };
    tracks.iter().filter(|t| matches(t)).map(|t| t.id.clone()).collect()
}

#[test]
fn listen_later_match_old_selection() {
    let tracks = fixture(2_000);
    let items = items(&tracks);
    let lib = library_of("listen-later", tracks.clone(), Default::default());
    for it in &items {
        match item_query(it) {
            None => assert_eq!(old_tracks(&tracks, it).len(), 1, "{}", it.key),
            Some(q) => assert_eq!(query_ids(&lib, &q), old_tracks(&tracks, it), "{}", item_uid(it.kind, &it.key)),
        }
    }
    for (kind, q, n) in [(ListenLaterFilterKind::All, "", items.len()), (ListenLaterFilterKind::Album, "", 4), (ListenLaterFilterKind::Artist, "", 3)] {
        assert_eq!(filter_listen_later(&items, kind, q).len(), n);
    }
    assert_eq!(format_added_ago(items[0].added_at_unix, NOW, LocaleId::En), "Just now");
}
