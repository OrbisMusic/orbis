use super::{ROWS_SQL, Refreshed, refresh_after};
use crate::testing::RawWriter;
use orbis_types::{AlbumMetadata, OnlineTrackInfo, StoreWrite, Track};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

fn track(id: &str, album: &str, path: &str) -> Track {
    Track {
        id: id.into(),
        title: id.into(),
        album: album.into(),
        artist: "BONDshineOficial".into(),
        genre: "Jazz".into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "flac".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from(path),
    }
}

fn writer(tag: &str) -> (RawWriter, PathBuf) {
    let dir = std::env::temp_dir().join(format!("orbis-display-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    (RawWriter::open(&dir.join("db.sqlite")), dir)
}

fn store(w: &RawWriter, write: StoreWrite) -> Refreshed {
    let mut out = Refreshed::default();
    crate::store_ops::exec_store(&w.conn, &mut None, &AtomicU64::new(0), &write, &mut out).unwrap();
    out
}

fn shown(conn: &Connection) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE visible = 1 ORDER BY lib_order").unwrap();
    stmt.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn saves_show_newest_first_with_each_album_in_release_order() {
    let (w, dir) = writer("order");
    store(&w, StoreWrite::UserTracks(vec![track("one", "Born", "/m/Born/01 a.flac"), track("two", "Born", "/m/Born/02 b.flac")]));
    // "two" is newer, but the album deals its slots by track number; "loose" (no album) is newest of all.
    assert_eq!(shown(&w.conn), ["one", "two"]);
    store(&w, StoreWrite::UserTracks(vec![track("loose", "", "/m/loose.flac")]));
    assert_eq!(shown(&w.conn), ["loose", "one", "two"]);
    // Re-saving "one" makes it the newest: the album's slots are now the top and the bottom, its order stays.
    store(&w, StoreWrite::UserTracks(vec![track("one", "Born", "/m/Born/01 a.flac")]));
    assert_eq!(shown(&w.conn), ["one", "loose", "two"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_album_profile_shows_at_once_and_reports_the_moved_key() {
    let (w, dir) = writer("profile");
    let raw = track("a", "Local Library", "/m/a.flac");
    store(&w, StoreWrite::UserTracks(vec![raw.clone()]));
    let album = AlbumMetadata {
        cluster_key: raw.cluster_key(),
        canonical_title: Some("Born".into()),
        online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "Viva!".into(), ..Default::default() }],
        ..Default::default()
    };
    let out = store(&w, StoreWrite::AlbumMetadata(album));
    assert!(out.changed);
    assert!(out.renames.albums.iter().any(|m| m.old == raw.cluster_key() && m.title == "Born"));
    let row = "SELECT disp_title, disp_album FROM tracks WHERE id = 'a'";
    let (title, album): (String, String) = w.conn.query_row(row, [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((title.as_str(), album.as_str()), ("Viva!", "Born"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_shows_once_and_its_older_row_returns_when_the_newer_is_removed() {
    let (mut w, dir) = writer("twin");
    store(&w, StoreWrite::UserTracks(vec![track("old", "", "/m/song.flac")]));
    store(&w, StoreWrite::UserTracks(vec![track("new", "", "/m/song.flac")]));
    assert_eq!(shown(&w.conn), ["new"]);
    let works = |c: &Connection| c.query_row("SELECT COUNT(*) FROM track_works WHERE track_id = 'new'", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(works(&w.conn), 1);
    let mut out = Refreshed::default();
    crate::writer_ops::exec_remove_tracks(&mut w.conn, &["new".to_string()], true, &mut out).unwrap();
    assert!(out.changed);
    assert_eq!(works(&w.conn), 0, "nothing is left of it in the classical index");
    assert_eq!(shown(&w.conn), ["old"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_launch_pass_writes_nothing_on_an_up_to_date_catalog() {
    let (w, dir) = writer("launch");
    store(&w, StoreWrite::UserTracks(vec![track("one", "Born", "/m/Born/01 a.flac"), track("two", "Born", "/m/Born/02 b.flac")]));
    let mut out = Refreshed::default();
    let last = refresh_after(&w.conn, 0, &mut out).unwrap();
    assert!(last.is_some() && !out.changed);
    assert_eq!(refresh_after(&w.conn, last.unwrap(), &mut out).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rows_of_a_batch_are_found_by_index() {
    let (w, dir) = writer("plan");
    let mut stmt = w.conn.prepare(&format!("EXPLAIN QUERY PLAN {ROWS_SQL}")).unwrap();
    // Unbound, like `listing::plan_tests`: the plan does not depend on the ids.
    let mut rows = stmt.raw_query();
    let mut lines: Vec<String> = Vec::new();
    while let Some(row) = rows.next().unwrap() {
        lines.push(row.get(3).unwrap());
    }
    assert!(lines.iter().all(|d| !d.starts_with("SCAN") || d.contains("json_each")), "{lines:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tag_and_genre_edits_update_display_and_fts_in_the_same_write() {
    let (w, dir) = writer("tag-edit");
    let mut tr = track("e", "Born", "/m/Born/01 e.flac");
    store(&w, StoreWrite::UserTracks(vec![tr.clone()]));
    tr.title = "Edited Song".into();
    tr.genre = "Ambient".into();
    let out = store(&w, StoreWrite::UserTracks(vec![tr]));
    assert!(out.changed);
    let row = "SELECT disp_title, title_sort, genre_resolved, genre_sort FROM tracks WHERE id = 'e'";
    let (title, t_sort, genre, g_sort): (String, String, String, String) =
        w.conn.query_row(row, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
    assert_eq!((title.as_str(), t_sort.as_str(), genre.as_str(), g_sort.as_str()), ("Edited Song", "edited song", "Ambient", "ambient"));
    let fts: String = w
        .conn
        .query_row("SELECT t.disp_title FROM tracks t JOIN tracks_fts ON tracks_fts.rowid = t.rowid WHERE tracks_fts MATCH '\"Edited\"'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fts, "Edited Song");
    let _ = std::fs::remove_dir_all(dir);
}
