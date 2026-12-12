#![allow(clippy::unwrap_used)]

use super::start_readers;
use crate::testing;
use orbis_types::library_query::{LibraryQuery, Listing};
use orbis_types::{PersistedSession, QueryRequest, Reply, StoreWrite};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-readers-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn store_write_session_round_trips() {
    let dir = temp_dir("session");
    let (db, store, _) = testing::open(&dir, "db.sqlite");
    let session = PersistedSession { volume: 33, liked: vec!["a".into()], ..PersistedSession::default_for(&[]) };
    assert!(db.store(StoreWrite::Session(Box::new(session.clone()))).unwrap());
    assert_eq!(store.load_session(&[]).expect("load session"), session);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn readers_drop_requests_whose_reply_is_closed() {
    let dir = temp_dir("closed");
    let (db, _, _) = testing::open(&dir, "db.sqlite");
    db.store(StoreWrite::CreateUserTag { name: "Vinyl".into(), color_hex: 1 }).unwrap();
    let readers = start_readers(&db, 2).unwrap();
    let (gone, gone_rx) = async_channel::bounded(1);
    drop(gone_rx);
    readers.0.send_blocking(QueryRequest::UserTags(gone)).unwrap();
    let (tx, rx) = async_channel::bounded(1);
    readers.0.send_blocking(QueryRequest::UserTags(tx)).unwrap();
    let tags = rx.recv_blocking().unwrap().unwrap();
    assert_eq!(tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Vinyl"]);
    let (tx, rx) = async_channel::bounded(1);
    readers.0.send_blocking(QueryRequest::Waveform("missing".into(), tx)).unwrap();
    assert_eq!(rx.recv_blocking().unwrap(), Some(None), "an unknown track has no waveform");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn connections_use_the_budgeted_pragmas() {
    let dir = temp_dir("pragmas");
    let (_db, store, _) = testing::open(&dir, "db.sqlite");
    let writer = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
    let pragma = |c: &rusqlite::Connection, p: &str| c.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(pragma(&writer, "journal_size_limit"), 64 << 20);
    assert_eq!(pragma(&writer, "cache_size"), -16_000);
    assert_eq!(pragma(&writer, "mmap_size"), 0, "no mmap: it counts toward RSS per connection");
    assert_eq!(pragma(&store.conn, "cache_size"), -8_000);
    assert_eq!(pragma(&store.conn, "mmap_size"), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_after_a_catalog_write_answers_none_so_the_ui_reopens() {
    let dir = temp_dir("generation");
    let (db, _, _) = testing::open(&dir, "db.sqlite");
    let readers = start_readers(&db, 2).unwrap();
    let ask = |build: &dyn Fn(Reply<Vec<String>>) -> QueryRequest| {
        let (tx, rx) = async_channel::bounded(1);
        readers.0.send_blocking(build(tx)).unwrap();
        rx.recv_blocking().unwrap()
    };
    let (tx, rx) = async_channel::bounded(1);
    readers.0.send_blocking(QueryRequest::Open(Listing::Tracks(LibraryQuery::default()), tx)).unwrap();
    let id = rx.recv_blocking().unwrap().unwrap().id;
    assert_eq!(ask(&|r| QueryRequest::TrackPage(id, 0, r)), Some(Vec::new()));
    db.store(StoreWrite::UserTracks(Vec::new())).unwrap();
    assert_eq!(ask(&|r| QueryRequest::TrackPage(id, 0, r)), None, "opened before the write: closed");
    let _ = std::fs::remove_dir_all(&dir);
}
