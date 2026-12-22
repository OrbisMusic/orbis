//! Read-only connections: the one opener and the reader threads behind `QueryHandle`.

use crate::{OrbisDb, OrbisStore, Result};
use orbis_types::{QueryHandle, QueryRequest, Reply};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::thread;

/// Every read-only connection: an 8 MiB page cache and no mmap (budget: writer 16 MiB + 8 MiB per reader).
pub(crate) const READER_PRAGMAS: &str = "PRAGMA busy_timeout = 5000; PRAGMA cache_size = -8000;";

/// Requests waiting for a reader; senders wait (backpressure) once it is full.
const QUEUED_READS: usize = 64;

pub(crate) fn open_read_only(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.execute_batch(READER_PRAGMAS)?;
    crate::library_query::register_functions(&conn)?;
    Ok(conn)
}

/// Starts `n` reader threads (at least one), each with its own read-only connection; they stop once every
/// `QueryHandle` is dropped. Listing pages need their listing's anchors, which live on one connection, so the first
/// reader serves every listing request and hands the rest to the others. Listings close when `db` changes the catalog.
pub fn start_readers(db: &OrbisDb, n: usize) -> Result<QueryHandle> {
    let (tx, rx) = async_channel::bounded::<QueryRequest>(QUEUED_READS);
    let (side_tx, side_rx) = async_channel::bounded::<QueryRequest>(QUEUED_READS);
    let n = n.max(1);
    for i in 0..n {
        let store = db.open_store(PathBuf::new())?;
        let (rx, side_rx) = (rx.clone(), side_rx.clone());
        // Only the first reader forwards: the side lane closes when it stops.
        let side_tx = (i == 0 && n > 1).then(|| side_tx.clone());
        thread::Builder::new().name(format!("orbis-db-reader-{i}")).spawn(move || {
            crate::qos::set_user_initiated_qos();
            let lane = if i == 0 { rx } else { side_rx };
            while let Ok(request) = lane.recv_blocking() {
                match &side_tx {
                    // A full side lane (slow reads piling up) never holds up a page: serve it here instead.
                    Some(side) if !request.is_listing() => {
                        if let Err(async_channel::TrySendError::Full(request)) = side.try_send(request) {
                            serve_guarded(&store, request);
                        }
                    }
                    _ => serve_guarded(&store, request),
                }
            }
        })?;
    }
    Ok(QueryHandle(tx))
}

fn serve_guarded(store: &OrbisStore, request: QueryRequest) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(store, request))).is_err() {
        eprintln!("orbis: db reader request panicked; continuing");
    }
}

/// Answers `reply` unless nobody waits for it any more; a failed read answers `None`.
fn answer<T>(reply: &Reply<T>, read: impl FnOnce() -> Option<T>) {
    if !reply.is_closed() {
        let _ = reply.try_send(read());
    }
}

fn serve(store: &OrbisStore, request: QueryRequest) {
    match request {
        QueryRequest::Open(listing, r) => answer(&r, || store.open_listing(&listing).ok()),
        QueryRequest::TrackPage(id, page, r) => answer(&r, || store.track_page(id, page).ok()),
        QueryRequest::GroupPage(id, page, r) => answer(&r, || store.group_page(id, page).ok()),
        QueryRequest::WorkPage(id, page, r) => answer(&r, || store.work_page(id, page).ok()),
        QueryRequest::Rows(ids, r) => answer(&r, || store.rows(&ids).ok()),
        QueryRequest::Waveform(id, r) => answer(&r, || Some(store.waveform(&id))),
        QueryRequest::ClassicalGraph(r) => answer(&r, || Some(store.load_classical_graph())),
        QueryRequest::UserTags(r) => answer(&r, || Some(store.load_user_tags())),
        QueryRequest::TagFacts(ids, r) => answer(&r, || Some(store.load_tag_facts(&ids))),
        QueryRequest::LibraryFacets(r) => answer(&r, || store.library_facets().ok()),
        QueryRequest::MixCandidates(history, r) => answer(&r, || store.mix_candidates(&history).ok()),
        QueryRequest::HomeFacts(history, top, r) => answer(&r, || store.home_facts(&history, top).ok()),
        QueryRequest::ArtistDetail(key, r) => answer(&r, || store.artist_detail(&key).ok()),
        QueryRequest::ArtistsPresent(keys, r) => answer(&r, || store.artists_present(&keys).ok()),
        QueryRequest::ArtistTotal(r) => answer(&r, || store.artist_total().ok()),
        QueryRequest::GenreFacts(name, albums, r) => answer(&r, || store.genre_facts(&name, albums).ok()),
        QueryRequest::ClassicalGroup(kind, q, key, r) => answer(&r, || store.classical_group(kind, &q, &key).ok()),
        QueryRequest::SlotPage(id, page, r) => answer(&r, || store.slot_page(id, page).ok()),
        QueryRequest::User(read) => user::serve(store, read),
        QueryRequest::SearchSection(q, hits, r) => answer(&r, || store.search_section(&q, &hits).ok()),
        QueryRequest::TrackMeta(ids, r) => answer(&r, || Some(store.load_track_metadata(&ids))),
        QueryRequest::AlbumMeta(keys, r) => answer(&r, || Some(store.load_album_metadata(&keys))),
        QueryRequest::ArtistMeta(keys, r) => answer(&r, || Some(store.load_artist_metadata(&keys))),
        QueryRequest::Measured(id, r) => answer(&r, || Some(store.measured_tempo_key(&id))),
        QueryRequest::MostCommonYear(ids, r) => answer(&r, || store.most_common_year(&ids)),
        QueryRequest::RecentTagUndo(r) => answer(&r, || Some(store.load_latest_tag_undo())),
        QueryRequest::TagActionGroups(r) => answer(&r, || store.list_tag_action_groups().ok()),
        QueryRequest::AlphaIndex(target, r) => answer(&r, || store.alpha_index(&target).ok()),
        QueryRequest::EnrichJobs(first, limit, r) => answer(&r, || store.enrich_jobs(&first, limit).ok()),
        QueryRequest::EnrichTracks(key, r) => answer(&r, || store.enrich_tracks(&key).ok()),
        QueryRequest::EnrichCounts(r) => answer(&r, || store.enrich_counts().ok()),
        // `orbis-control` serves these in front of the readers; one that got here closes its reply unanswered.
        QueryRequest::LocalLyrics(..)
        | QueryRequest::Spectrogram(_)
        | QueryRequest::LiveRadio(_)
        | QueryRequest::InspectTags(..)
        | QueryRequest::ReadTrackCover(..) => {}
    }
}

mod smart;
mod user;

#[cfg(test)]
mod tests;
