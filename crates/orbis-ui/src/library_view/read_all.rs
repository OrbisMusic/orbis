//! One-off reads of a whole (small) track list for actions that need its rows at once, such as the AI generators.

use orbis_types::library_query::{LibraryQuery, Listing, PAGE_ROWS, QuerySort};
use orbis_types::{QueryHandle, QueryRequest, Track};

/// The tracks of the album with this cluster key, in library order.
pub fn album_tracks_query(cluster_key: &str) -> LibraryQuery {
    LibraryQuery { album_key: Some(cluster_key.to_string()), sort: QuerySort::Index, ..LibraryQuery::default() }
}

/// The tracks of the artist with this key, in library order.
pub fn artist_tracks_query(artist_key: &str) -> LibraryQuery {
    LibraryQuery { artist_key: Some(artist_key.to_string()), sort: QuerySort::Index, ..LibraryQuery::default() }
}

/// The first `cap` rows of `query` in listing order, read page by page; `None` when a read failed (the readers keep
/// only a few listings open, so another page opening one meanwhile can fail this read).
pub async fn read_query_tracks(queries: &QueryHandle, query: LibraryQuery, cap: u64) -> Option<Vec<Track>> {
    let info = queries.ask(|r| QueryRequest::Open(Listing::Tracks(query), r)).await?;
    let mut ids: Vec<String> = Vec::new();
    for page in 0..info.total.min(cap).div_ceil(PAGE_ROWS) {
        ids.extend(queries.ask(|r| QueryRequest::TrackPage(info.id, page, r)).await?);
    }
    ids.truncate(usize::try_from(cap).unwrap_or(usize::MAX));
    if ids.is_empty() {
        return Some(Vec::new());
    }
    queries.ask(|r| QueryRequest::Rows(ids, r)).await
}
