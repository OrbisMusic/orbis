#![allow(clippy::unwrap_used)]
use orbis_db::{Error, OrbisDb, OrbisStore};
use orbis_types::library_query::{GroupKind, LibraryQuery, Listing, ListingId};

#[test]
fn closed_and_mismatched_listings_return_listing_closed() {
    let dir = std::env::temp_dir().join(format!("orbis-db-err-gaps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("orbis.sqlite");
    let db = OrbisDb::open(&db_path).unwrap();
    let store = OrbisStore::open(&db_path, dir.clone()).unwrap();

    assert!(matches!(store.track_page(ListingId(999), 0), Err(Error::ListingClosed(999))));
    assert!(matches!(store.group_page(ListingId(999), 0), Err(Error::ListingClosed(999))));

    let tracks_info = store.open_listing(&Listing::Tracks(LibraryQuery::default())).unwrap();
    assert!(matches!(store.group_page(tracks_info.id, 0), Err(Error::ListingClosed(id)) if id == tracks_info.id.0));

    let groups_info = store.open_listing(&Listing::Groups(GroupKind::Album)).unwrap();
    assert!(matches!(store.track_page(groups_info.id, 0), Err(Error::ListingClosed(id)) if id == groups_info.id.0));

    drop(store);
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}
