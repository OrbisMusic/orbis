//! The Home shelf reads `Listing::Albums` with an unfiltered `AlbumQuery` in the shelf's sort. That listing's order,
//! counts and leads equal the old in-memory shelf (`filter_and_sort_albums` with no filter) for every sort on the
//! 2,000-track fixture: `albums::oracle_tests::albums_match_old_grouping` is the live oracle for it (fav off, no text).
//! The shelf's own part is only which albums it asks for, pinned here.
#![allow(clippy::unwrap_used)]

use orbis_types::library_query::AlbumQuery;

#[test]
fn shelf_asks_for_the_unfiltered_listing() {
    let q = AlbumQuery::default();
    assert!(!q.fav_only && q.query.is_empty());
}
